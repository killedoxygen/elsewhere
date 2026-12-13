use super::{Conflict, Engine, Node, Policy, Pool, Progress, Stamp, Transfer};
use crate::files::Kind;
use anyhow::{Result, bail, ensure};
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

    pub(super) async fn copy(
        &self,
        engine: &Engine,
        progress: &Progress,
        source: Stamp,
    ) -> Result<()> {
        let _slot = engine.slots.acquire().await?;
        progress.check()?;
        let pool = &engine.pool;
        let existing = self.to.stamp(pool).await?;
        if let Some(old) = &existing {
            let conflict = || Conflict {
                current: None,
                existing: old.clone(),
                incoming: source.clone(),
            };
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
                Policy::Continue if old.kind == Kind::File && old.size == source.size => {
                    let (a, b) = tokio::try_join!(self.from.digest(pool), self.to.digest(pool))?;
                    if a == b {
                        progress.reused.fetch_add(old.size, Relaxed);
                        progress.bytes.fetch_add(old.size, Relaxed);
                        return Ok(());
                    }
                    return Err(conflict().into());
                }
                _ => return Err(conflict().into()),
            }
        }
        let temp = self.partial()?;
        let mut owned = false;
        let mut filled = false;
        let result = async {
            let mut reader = self.from.reader(pool).await?;
            let offset = if self.resume {
                temp.resume_offset(pool, &mut reader, progress).await?
            } else {
                None
            };
            let size = temp
                .fill(
                    pool,
                    &mut reader,
                    offset,
                    progress,
                    existing.as_ref().and_then(|m| m.mode),
                    &mut owned,
                )
                .await?;
            filled = true;
            progress.check()?;
            ensure!(
                size == source.size && self.from.file(pool).await? == source,
                "Source changed during transfer. Retry to copy the new version."
            );
            if let Some(guard) = &self.guard {
                if let Some(hash) = guard.source {
                    ensure!(
                        temp.digest(pool).await? == hash,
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
            if existing.is_some() {
                ensure!(
                    self.to.stamp(pool).await? == existing,
                    "The destination changed during transfer. Review before retrying."
                );
            }
            progress.check()?;
            temp.publish(&self.to, pool, existing.is_some()).await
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
