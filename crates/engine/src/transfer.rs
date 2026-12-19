pub use folder::{MAX_PENDING_FILES, PARALLEL_FILES, concurrency, directory_limit, file_limit};
mod copy;
mod dates;
mod limits;
pub use limits::FileLimit;
mod folder;
mod moving;
mod node;
mod options;
pub use options::Bandwidth;
mod output;
pub use output::{Output, Version};
mod parallel;
mod parents;
pub mod permissions;
pub(crate) mod publication;
#[cfg(test)]
mod recovery_tests;
mod slots;
mod stage;
mod stream;
#[cfg(test)]
mod tests;
mod verify;

use anyhow::{Context, Result, ensure};
use explorer::Kind;
pub use node::{Node, Pool, Stamp, permission_mode};
use serde::{Deserialize, Serialize};
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
};
pub use stream::{Fingerprint, Reader};
use tokio::sync::Semaphore;

// Larger files use a streaming digest and a comparison permit.
pub(crate) const SMALL_COMPARE_LIMIT: u64 = 128 * 1024;

#[derive(Default)]
pub struct Progress {
    pub bytes: AtomicU64,
    require_listed_types: bool,
    verify: AtomicBool,
    files: OnceLock<Arc<FileLimit>>,
    preserve_modified: AtomicBool,
    movement: OnceLock<moving::Manifest>,
    output: OnceLock<std::sync::Mutex<Option<Output>>>,
    bandwidth: OnceLock<Arc<Bandwidth>>,
    pub verified: AtomicU64,
    pub digest: OnceLock<String>,
    pub reused: AtomicU64,
    pub checking: AtomicU64,
    pub publishing: AtomicBool,
    pub(crate) checkpoints: AtomicBool,
    pub cancel: AtomicBool,
    pub pause: AtomicBool,
    pub skipped: AtomicU64,
    pub striped: AtomicBool,
    pub folder_started: AtomicBool,
    channel_failure: OnceLock<Arc<AtomicBool>>,
    pub source: OnceLock<Stamp>,
}

impl Progress {
    /// A desktop export promises the listed kinds to another application.
    /// A changed file must never turn into an unexpected recursive copy.
    pub fn for_export() -> Self {
        Self {
            require_listed_types: true,
            ..Self::default()
        }
    }

    /// Only persist provider state when the caller can recover the parent job.
    pub fn enable_checkpoints(&self) {
        self.checkpoints.store(true, Relaxed);
    }

    pub fn lost_channel(&self) -> bool {
        self.channel_failure
            .get()
            .is_some_and(|lost| lost.load(Relaxed))
    }

    pub(crate) fn check(&self) -> Result<()> {
        ensure!(!self.cancel.load(Relaxed), "Canceled");
        ensure!(!self.pause.load(Relaxed), "Paused");
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Policy {
    Ask,
    SkipExisting,
    Replace,
    Continue,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Guard {
    /// New files in a comparison do not need a full download just for review.
    pub source_info: Option<(u64, Option<std::time::SystemTime>)>,
    pub approved: Option<Stamp>,
    pub source: Option<Fingerprint>,
    pub destination: Option<Fingerprint>,
}

impl Guard {
    // A new file's source metadata was checked before staging. Only a
    // reviewed replacement still needs handles for content checks.
    fn needs_readback(&self) -> bool {
        self.source.is_some() || self.destination.is_some() || self.approved.is_some()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Transfer {
    pub id: u64,
    pub from: Node,
    pub to: Node,
    pub kind: Kind,
    pub policy: Policy,
    pub guard: Option<Guard>,
    pub root: Option<Node>,
    /// The folder this was sent to, when it lands deeper: the folders between are made on
    /// the way. Unlike `root`, a folder sent this way is still copied whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub under: Option<Node>,
    pub resume: bool,
    /// Interrupted parallel writes can leave a noncontiguous tail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interrupted_source: Option<Stamp>,
    /// Publication started but its outcome was not confirmed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub publish_pending: bool,
}

/// Retrying this partial unchanged would always fail. Leave it intact until
/// the user explicitly chooses to discard it and copy from the beginning.
#[derive(Debug)]
pub struct RestartRequired(pub(crate) &'static str);
impl std::fmt::Display for RestartRequired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for RestartRequired {}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Conflict {
    pub current: Option<Fingerprint>,
    pub existing: Stamp,
    pub incoming: Stamp,
}
impl std::fmt::Display for Conflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("The destination already exists")
    }
}
impl std::error::Error for Conflict {}

#[derive(Clone)]
pub struct Engine {
    pub pool: Pool,
    pub slots: Arc<Semaphore>,
}

impl Transfer {
    pub fn new(from: Node, to: Node, kind: Kind) -> Self {
        Self {
            id: fastrand::u64(..),
            from,
            to,
            kind,
            policy: Policy::Ask,
            guard: None,
            root: None,
            under: None,
            resume: false,
            confirmed: None,
            interrupted_source: None,
            publish_pending: false,
        }
    }
    pub fn resolve(&mut self, conflict: &Conflict, policy: Policy) {
        if self.publish_pending {
            // Approval is for the destination. A lost rename reply may have
            // left the previous staging name in someone else's hands.
            self.id = fastrand::u64(..);
            self.confirmed = None;
            self.publish_pending = false;
        }
        self.policy = policy;
        if self.kind != Kind::File {
            return;
        }
        let guard = self.guard.get_or_insert_default();
        guard.approved = (policy == Policy::Replace).then(|| conflict.existing.clone());
        guard.destination = if policy == Policy::Replace {
            conflict.current
        } else {
            None
        };
    }

    pub fn hosts(&self) -> impl Iterator<Item = &str> {
        [self.from.host(), self.to.host()].into_iter().flatten()
    }

    /// Bind resumable actions to the transport and resolved account. Built-in
    /// SSH includes its verified server key, even for an aliased address.
    pub fn route(&self, pool: &Pool) -> Option<Fingerprint> {
        use sha2::{Digest, Sha256};
        let mut digest = Sha256::new();
        for host in self.hosts() {
            let session = pool.get(host)?;
            for value in [
                host,
                session.transport().label(),
                session.account.as_deref().unwrap_or_default(),
                session.fingerprint.as_deref().unwrap_or_default(),
            ] {
                digest.update((value.len() as u64).to_be_bytes());
                digest.update(value.as_bytes());
            }
        }
        Some(digest.finalize().into())
    }
    pub fn upload(&self) -> bool {
        self.to.host().is_some()
    }
    pub async fn run(&self, engine: Engine, progress: Arc<Progress>) -> Result<()> {
        progress.check()?;
        ensure!(
            self.from != self.to,
            "Choose a different destination folder."
        );
        let server = self.same_server(&engine.pool, &progress);
        let run = self.execute(&engine, progress);
        // Keep negotiation in flight across both metadata lookups. The
        // actual copy still waits for the destination and file permits.
        if let Some((channels, latency)) = server
            && channels.cold()
        {
            tokio::pin!(run);
            tokio::select! {
                result = &mut run => result,
                _ = channels.negotiate(latency) => run.await,
            }
        } else {
            run.await
        }
    }

    async fn execute(&self, engine: &Engine, progress: Arc<Progress>) -> Result<()> {
        let meta = self
            .from
            .stamp(&engine.pool)
            .await?
            .context("The source no longer exists")?;
        if self.resume
            && let Some(previous) = &self.interrupted_source
        {
            ensure!(
                *previous == meta,
                RestartRequired(
                    "The source changed while the transfer was interrupted. Choose Start over to copy the new version."
                )
            );
        }
        if progress.require_listed_types {
            ensure!(
                meta.kind == self.kind,
                "The source type changed since it was listed."
            );
        }
        let _ = progress.source.set(meta.clone());
        if let Some(reviewed) = self.guard.as_ref().and_then(|g| g.source_info) {
            ensure!(
                meta.kind == self.kind && reviewed == (meta.size, meta.modified),
                "The source changed since review. Compare again."
            );
        }
        if let Some(under) = &self.under {
            self.ensure_parents(under, &engine.pool).await?;
        }
        if let Some(root) = &self.root {
            ensure!(
                meta.kind == self.kind,
                "The source type changed since review."
            );
            self.ensure_parents(root, &engine.pool).await?;
            if self.kind == Kind::Folder {
                return self.to.create_dir(&engine.pool).await;
            }
        }
        if meta.kind == Kind::Folder {
            self.folder(engine.clone(), progress, meta).await
        } else {
            ensure!(
                meta.kind == Kind::File,
                "Links and special files can’t be transferred."
            );
            self.copy(engine, &progress, meta).await
        }
    }
}
