//! An opt-in file checkpoint belongs to a single destination. Take an OS lock
//! while it is active and reconstruct paths exclusively from this invocation.
use super::*;
use crate::{
    transfer::{Fingerprint, Pool, Stamp},
    workspace::store,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint {
    version: u8,
    id: u64,
    source: Node,
    target: Node,
    route: Fingerprint,
    stamp: Stamp,
    approved: Option<Stamp>,
    previous: Option<Fingerprint>,
}

pub struct Recovery {
    _lock: File,
    file: PathBuf,
}

impl Recovery {
    pub async fn prepare(
        job: &mut Transfer,
        src: &Stamp,
        pool: &Pool,
        replace: bool,
        persist: bool,
    ) -> Result<Option<Self>> {
        let mut active = None;
        let old = job.to.stamp(pool).await?;
        let route = job
            .route(pool)
            .context("A connection closed before the copy started")?;
        if persist {
            ensure!(
                src.kind == Kind::File,
                "Use --resume with a regular file. For folders rerun sync."
            );
            let dir = dirs::config_dir()
                .context("Missing settings directory")?
                .join("elsewhere/automation");
            std::fs::create_dir_all(&dir)?;
            let id = format!("{:x}", Sha256::digest(serde_json::to_vec(&job.to)?));
            let lock = OpenOptions::new()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(dir.join(format!("{id}.lock")))?;
            lock.try_lock()
                .context("Another copy is using this destination")?;
            let file = dir.join(format!("{id}.json"));
            if file.try_exists()? {
                let prior: Checkpoint = serde_json::from_slice(&std::fs::read(&file)?)?;
                ensure!(
                    prior.version == 1
                        && prior.source == job.from
                        && prior.target == job.to
                        && prior.stamp == *src
                        && prior.route == route,
                    "The interrupted copy has a different source or server identity. Review the paths and start a fresh copy without --resume."
                );
                ensure!(
                    prior.approved.is_none() || replace,
                    "Retry the reviewed replacement with --replace"
                );
                job.id = prior.id;
                job.interrupted_source = Some(prior.stamp);
                job.resume = true;
                let unchanged = old == prior.approved
                    && match prior.previous {
                        Some(hash) => job.to.digest(pool).await? == hash,
                        None => old.is_none(),
                    };
                if !unchanged {
                    // A crash after publication may leave a stale checkpoint.
                    // Accept only a byte-for-byte match, never a new replacement.
                    ensure!(
                        old.is_some() && job.partial()?.stamp(pool).await?.is_none(),
                        "The destination changed after interruption. Review before copying."
                    );
                    job.publish_pending = true;
                    // A disappearing destination between this check and the
                    // engine's stat must not turn reconciliation into a write.
                    job.guard = Some(Guard {
                        destination: Some(job.to.digest(pool).await?),
                        ..Guard::default()
                    });
                } else if prior.approved.is_some() {
                    job.policy = Policy::Replace;
                    job.guard = Some(Guard {
                        approved: prior.approved,
                        destination: prior.previous,
                        ..Guard::default()
                    });
                }
                return Ok(Some(Self { _lock: lock, file }));
            }
            active = Some(Self { _lock: lock, file });
        }
        let mut previous = None;
        if let Some(old) = &old {
            ensure!(
                replace && src.kind == Kind::File && old.kind == Kind::File,
                "Destination exists. Use --replace for a file or sync for folders."
            );
            job.policy = Policy::Replace;
            previous = Some(job.to.digest(pool).await?);
            job.guard = Some(Guard {
                approved: Some(old.clone()),
                destination: previous,
                ..Guard::default()
            });
        }
        if let Some(state) = &active {
            store::write(
                &state.file,
                &Checkpoint {
                    version: 1,
                    id: job.id,
                    source: job.from.clone(),
                    target: job.to.clone(),
                    route,
                    stamp: src.clone(),
                    approved: old,
                    previous,
                },
            )?;
        }
        Ok(active)
    }
    pub fn finish(self) -> Result<()> {
        std::fs::remove_file(self.file)
            .context("Copy completed but the recovery checkpoint could not be cleared")
    }
}
