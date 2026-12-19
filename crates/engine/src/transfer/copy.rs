use super::publication::Revision;
use super::{Conflict, Node, Policy, Pool, Progress, Stamp, Transfer};
use anyhow::{Result, ensure};
use explorer::Kind;
use sha2::{Digest, Sha256};
use std::sync::atomic::Ordering::Relaxed;

impl Transfer {
    /// Abandon any unfinished provider upload before discarding its staging key.
    pub async fn discard_partial(&self, pool: &Pool) -> Result<()> {
        if !self.resume || self.kind != Kind::File {
            return Ok(());
        }
        let temp = self.partial()?;
        // A lost rename reply leaves neither the presence nor the absence of
        // the destination as proof of ownership of the old staging name.
        // Only a journaled upload ID can still be abandoned in that case.
        if self.publish_pending && self.to.stamp(pool).await?.is_some() {
            return Ok(());
        }
        if let Node::Remote(_, path) = &temp
            && let Some(s) = temp.storage(pool)
        {
            s.discard_upload(path).await?;
        }
        if !self.publish_pending
            && temp
                .stamp(pool)
                .await?
                .is_some_and(|s| s.kind == Kind::File)
        {
            temp.remove_file(pool).await?;
        }
        Ok(())
    }
    pub fn partial(&self) -> Result<Node> {
        let digest = Sha256::digest(self.to.label().as_bytes());
        let hash = u64::from_be_bytes(digest[..8].try_into().unwrap());
        self.to
            .parent()
            .child(&format!(".elsewhere-{:016x}-{hash:016x}.part", self.id))
    }

    pub(super) async fn copy_with_slot(
        &self,
        pool: &Pool,
        progress: &Progress,
        source: Stamp,
        slot: super::slots::Slot<'_>,
        existing: Option<Stamp>,
    ) -> Result<()> {
        progress.check()?;
        if let Some(old) = &existing {
            let conflict = || Conflict {
                current: None,
                existing: old.clone(),
                incoming: source.clone(),
            };
            // A successful rename may have lost its reply. Never issue a
            // second replacement just because the prior transfer timed out.
            if self.resume && self.publish_pending {
                if self.already_published(pool, &source, old, progress).await? {
                    return Ok(());
                }
                return Err(conflict().into());
            }
            match self.policy {
                Policy::SkipExisting => {
                    progress.skipped.fetch_add(1, Relaxed);
                    return Ok(());
                }
                Policy::Replace if old.kind == Kind::File => {
                    if let Some(approved) = self.guard.as_ref().and_then(|g| g.approved.as_ref())
                        && old != approved
                    {
                        return Err(conflict().into());
                    }
                }
                Policy::Continue
                    if self.already_published(pool, &source, old, progress).await? =>
                {
                    return Ok(());
                }
                _ => return Err(conflict().into()),
            }
        }
        let target = Revision::capture(&self.to, pool, existing.is_some()).await?;
        let temp = self.partial()?;
        let mut owned = false;
        let mut filled = false;
        let mut publishing = false;
        let result = async {
            let mode = existing.as_ref().and_then(|m| m.mode);
            let (size, saved) = self
                .stage(
                    pool,
                    progress,
                    &temp,
                    super::stage::Staging {
                        size: source.size,
                        mode,
                        offset: None,
                    },
                    &mut owned,
                    slot.lane(),
                )
                .await
                .inspect_err(|error| {
                    if slot.lane().is_some_and(|lane| lane.failed(error)) {
                        progress
                            .channel_failure
                            .get_or_init(Default::default)
                            .store(true, Relaxed);
                    }
                })?;
            filled = true;
            // Let the next file start while the server verifies and
            // publishes this one. Guarded copies may still need readers.
            let verify = progress.verify.load(Relaxed);
            let held = (verify
                || self
                    .guard
                    .as_ref()
                    .is_some_and(super::Guard::needs_readback))
            .then_some(slot);
            progress.check()?;
            // A successful write only accounts for bytes the client submitted.
            // Verify the closed file before letting it replace a user's copy.
            let (current, written) = match saved {
                Some(stamp) => (self.from.file(pool).await?, stamp),
                None => tokio::try_join!(self.from.file(pool), temp.file(pool))?,
            };
            ensure!(
                size == source.size && current == source,
                "Source changed during transfer. Retry to copy the new version."
            );
            ensure!(
                written.kind == Kind::File && written.size == size,
                "The saved file has an unexpected length. The destination was left untouched."
            );
            let verified = if verify {
                Some(
                    progress
                        .verify_copy(
                            &self.from,
                            &temp,
                            pool,
                            &source,
                            &written,
                            held.as_ref().and_then(|s| s.lane()),
                        )
                        .await?,
                )
            } else {
                None
            };
            if let Some(guard) = &self.guard {
                if let Some(hash) = guard.source {
                    let actual = match verified {
                        Some(h) => h,
                        None => temp.digest(pool).await?,
                    };
                    ensure!(
                        actual == hash,
                        "The source has changed since review. Compare again."
                    );
                }
                if let Some(hash) = guard.destination {
                    ensure!(
                        existing.is_some(),
                        "The destination disappeared. Compare again."
                    );
                    let current = self.to.digest(pool).await?;
                    if current != hash {
                        return Err(Conflict {
                            current: Some(current),
                            existing: existing.clone().unwrap(),
                            incoming: source.clone(),
                        }
                        .into());
                    }
                }
            }
            if progress.preserve_modified.load(Relaxed)
                && let Some(date) = source.modified
            {
                temp.preserve_date(pool, date).await?;
            }
            if existing.is_some() {
                ensure!(
                    self.to.stamp(pool).await? == existing
                        && Revision::capture(&self.to, pool, true).await? == target,
                    "The destination changed during transfer. Review before retrying."
                );
            }
            progress.check()?;
            if self.kind == Kind::File {
                progress.publishing.store(true, Relaxed);
            }
            progress.created(&self.to, &temp).await;
            publishing = true;
            temp.publish(&self.to, pool, &target, progress.checkpoints.load(Relaxed))
                .await?;
            if let Some(hash) = verified {
                progress.record_verified(hash);
                progress.published(self, &source, pool).await?;
            }
            Ok(())
        }
        .await;
        if result.is_err()
            // After a lost reply the staging name may have been reused.
            // Never clean up that name blindly.
            && !publishing
            && owned
            && (progress.cancel.load(Relaxed) || (filled && !progress.pause.load(Relaxed)))
        {
            let _ = temp.remove_file(pool).await;
        }
        result.map_err(|error| {
            if let Some(io) = error.downcast_ref::<std::io::Error>()
                && matches!(
                    io.kind(),
                    std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded
                )
            {
                return error.context("Out of space at the destination. Free up space and retry.");
            }
            error
        })
    }
}
