use super::{Conflict, Node, Policy, Pool, Progress, Stamp, Transfer};
use anyhow::{Result, bail, ensure};
use explorer::Kind;
use sha2::{Digest, Sha256};
use std::sync::atomic::Ordering::Relaxed;

impl Transfer {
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
            if self.resume && self.publish_pending && self.partial()?.stamp(pool).await?.is_none() {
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
        let temp = self.partial()?;
        let mut owned = false;
        let mut filled = false;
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
                    self.to.stamp(pool).await? == existing,
                    "The destination changed during transfer. Review before retrying."
                );
            }
            progress.check()?;
            if self.upload() && self.kind == Kind::File {
                progress.publishing.store(true, Relaxed);
            }
            temp.publish(&self.to, pool, existing.is_some()).await?;
            if let Some(hash) = verified {
                progress.record_verified(hash);
                progress.published(self, &source, pool).await?;
            }
            Ok(())
        }
        .await;
        if result.is_err()
            && owned
            && (progress.cancel.load(Relaxed) || (filled && !progress.pause.load(Relaxed)))
        {
            let _ = temp.remove_file(pool).await;
        }
        result
    }
}

impl Node {
    /// Only a reviewed replacement may overwrite an existing file.
    async fn publish(&self, to: &Self, pool: &Pool, replace: bool) -> Result<()> {
        match (self, to) {
            (Self::Local(temp), Self::Local(dest)) => {
                if replace {
                    tokio::fs::rename(temp, dest).await?
                } else {
                    let (temp, dest) = (temp.clone(), dest.clone());
                    tokio::task::spawn_blocking(move || renamore::rename_exclusive(temp, dest))
                        .await??;
                }
            }
            (Self::Remote(_, temp), Self::Remote(_, dest)) => {
                if let Some(provider) = self.storage(pool) {
                    return provider.rename(temp, dest, replace).await;
                }
                let fs = self.fs(pool)?;
                if replace {
                    ensure!(
                        fs.posix_rename(temp.as_str(), dest.as_str()).await?,
                        "This server doesn’t support atomic replacement. Choose Keep both."
                    );
                } else {
                    fs.rename(temp.as_str(), dest.as_str()).await?
                }
            }
            _ => bail!("Temporary files must be on the destination volume"),
        }
        Ok(())
    }
}
