pub use folder::PARALLEL_FILES;
mod copy;
mod folder;
mod node;
mod parents;
#[cfg(test)]
mod recovery_tests;
mod stream;
#[cfg(test)]
mod tests;

use crate::files::Kind;
use anyhow::{Context, Result, ensure};
pub use node::{Node, Pool, Stamp};
use serde::{Deserialize, Serialize};
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
};
pub use stream::Fingerprint;
use tokio::sync::Semaphore;

#[derive(Default)]
pub struct Progress {
    pub bytes: AtomicU64,
    pub cancel: AtomicBool,
    pub pause: AtomicBool,
    pub skipped: AtomicU64,
    pub source: OnceLock<(Kind, u64)>,
}

impl Progress {
    fn check(&self) -> Result<()> {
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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Guard {
    pub source: Option<Fingerprint>,
    pub destination: Option<Fingerprint>,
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
    pub resume: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Conflict {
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
            resume: false,
        }
    }
    pub fn hosts(&self) -> impl Iterator<Item = &str> {
        [self.from.host(), self.to.host()].into_iter().flatten()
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
        let meta = self
            .from
            .stamp(&engine.pool)
            .await?
            .context("The source no longer exists")?;
        let _ = progress.source.set((meta.kind, meta.size));
        if self.root.is_some() {
            ensure!(
                meta.kind == self.kind,
                "The source type changed since review."
            );
            self.ensure_parents(&engine.pool).await?;
            if self.kind == Kind::Folder {
                return self.to.create_dir(&engine.pool).await;
            }
        }
        if meta.kind == Kind::Folder {
            self.folder(engine, progress, meta).await
        } else {
            ensure!(
                meta.kind == Kind::File,
                "Links and special files can’t be transferred."
            );
            self.copy(&engine, &progress, meta).await
        }
    }
}
