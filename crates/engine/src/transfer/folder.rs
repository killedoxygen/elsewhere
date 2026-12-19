use super::{Conflict, Engine, Node, Policy, Pool, Progress, Stamp, Transfer};
use anyhow::{Context, Result, ensure};
use explorer::Kind;
use futures_util::{StreamExt, stream::FuturesUnordered};
use std::sync::{Arc, atomic::Ordering::Relaxed};
use tokio::task::JoinSet;

pub const PARALLEL_FILES: usize = 48;
pub const MAX_PENDING_FILES: usize = PARALLEL_FILES + crate::remote::channels::BATCH_FILES;

pub fn directory_limit(pool: &Pool) -> usize {
    if pool.values().any(|s| s.storage().is_some()) {
        6
    } else if pool.values().any(|s| s.latency().as_millis() >= 10) {
        32
    } else {
        8
    }
}

pub fn file_limit(pool: &Pool) -> usize {
    if pool
        .values()
        .any(|s| s.channels.is_some() && s.latency().as_millis() >= 10)
    {
        return MAX_PENDING_FILES;
    }
    if pool
        .values()
        .any(|s| s.storage().is_none() && s.latency().as_millis() >= 1)
    {
        return 2 * PARALLEL_FILES;
    }
    concurrency(pool)
}

// A second batch can prepare metadata or use spare SFTP subsystems.
// The shared data semaphore continues to bound all ordinary streams.
pub fn concurrency(pool: &Pool) -> usize {
    if pool.values().any(|session| session.channels.is_some()) {
        2 * PARALLEL_FILES
    } else if pool
        .values()
        .any(|session| session.latency().as_millis() >= 10)
    {
        PARALLEL_FILES
    } else {
        16
    }
}

impl Transfer {
    fn check_recursion(&self) -> Result<()> {
        let nested = match (&self.from, &self.to) {
            (Node::Local(a), Node::Local(b)) => b.starts_with(a),
            (Node::Remote(h, a), Node::Remote(k, b)) => {
                h == k && b.starts_with(&format!("{}/", a.trim_end_matches('/')))
            }
            _ => false,
        };
        ensure!(!nested, "A folder can’t be copied into itself.");
        Ok(())
    }

    pub(super) async fn folder(
        &self,
        engine: Engine,
        progress: Arc<Progress>,
        meta: Stamp,
    ) -> Result<()> {
        self.check_recursion()?;
        // A dropped path may have been queued as a file before its first
        // stat. Checking for a file partial never authorizes a folder merge.
        let resume = self.resume && self.kind == Kind::Folder;
        let mut todo = vec![(self.from.clone(), self.to.clone())];
        let directories = directory_limit(&engine.pool);
        let mut pending = FuturesUnordered::new();
        let limit = file_limit(&engine.pool);
        let mut tasks = JoinSet::<Result<()>>::new();
        // Drain active writes on failure. Dropping an in-flight close can leave
        // a handle open on the server while the user is already retrying.
        let result = async {
            loop {
                while pending.len() < directories
                    && let Some(pair) = todo.pop()
                {
                    progress.check()?;
                    pending.push(self.visit(pair, &engine.pool, &progress, &meta, resume));
                }
                let Some(result) = pending.next().await else {
                    break;
                };
                let (from, to, entries) = result?;
                self.prepare_batch(&engine.pool, &progress, &entries).await;
                for entry in entries {
                    progress.check()?;
                    let src = from.child(&entry.name)?;
                    let dst = to.child(&entry.name)?;
                    match entry.kind {
                        Kind::Folder => todo.push((src, dst)),
                        Kind::File => {
                            if tasks.len() >= limit {
                                tasks.join_next().await.unwrap()??;
                            }
                            let mut child = Transfer::new(src, dst, Kind::File);
                            child.id = self.id;
                            child.resume = resume;
                            child.policy = if resume && self.policy == Policy::Ask {
                                Policy::Continue
                            } else {
                                self.policy
                            };
                            let worker = engine.clone();
                            let meter = progress.clone();
                            tasks.spawn(async move {
                                let _permits =
                                    child.reserve(&worker.pool, |s| &s.folder_files).await?;
                                meter.check()?;
                                let file = child.from.file(&worker.pool).await?;
                                child
                                    .copy(&worker, &meter, file)
                                    .await
                                    .with_context(|| format!("Couldn’t copy {}", child.from.name()))
                            });
                        }
                        Kind::Link | Kind::Other => {
                            progress.skipped.fetch_add(1, Relaxed);
                        }
                    }
                }
            }
            Ok(())
        }
        .await;
        let mut complete = result;
        while pending.next().await.is_some() {}
        drop(pending);
        while let Some(out) = tasks.join_next().await {
            if complete.is_ok() {
                complete = out?;
            }
        }
        // A conflict inside a resumed tree belongs to the folder job.
        // Never present a single-file replacement as consent for the whole tree.
        if complete.as_ref().is_err_and(|e| e.is::<Conflict>())
            && resume
            && let Some(existing) = self.to.stamp(&engine.pool).await?
        {
            return Err(Conflict {
                current: None,
                existing,
                incoming: meta,
            }
            .into());
        }
        complete
    }

    async fn visit(
        &self,
        (from, to): (Node, Node),
        pool: &Pool,
        progress: &Progress,
        meta: &Stamp,
        resume: bool,
    ) -> Result<(Node, Node, Vec<explorer::Entry>)> {
        let _permits = self.reserve(pool, |s| &s.folder_lookups).await?;
        progress.check()?;
        // Only independent operations overlap. Always settle an outstanding
        // mkdir, even if the source listing fails.
        let original = if progress.movement.get().is_some() || progress.require_listed_types {
            let stamp = from.stamp(pool).await?.context("Folder disappeared")?;
            ensure!(
                stamp.kind == Kind::Folder,
                "Folder changed during the transfer"
            );
            Some(stamp)
        } else {
            None
        };
        let (created, entries) =
            tokio::join!(self.ensure_folder(&to, pool, meta, resume), from.list(pool));
        created?;
        progress.created(&to, &to).await;
        progress.folder_started.store(true, Relaxed);
        let entries = entries?;
        if let Some(source) = original {
            progress.made_directory(from.clone(), to.clone(), source, entries.len());
        }
        Ok((from, to, entries))
    }

    async fn ensure_folder(
        &self,
        to: &Node,
        pool: &Pool,
        meta: &Stamp,
        resume: bool,
    ) -> Result<()> {
        // SFTP mkdir exclusively creates a directory. Only a failed mkdir
        // needs a separate lookup to distinguish a conflict from an error.
        let existing = if to.host().is_some() && to.storage(pool).is_none() {
            match to.create_dir(pool).await {
                Ok(()) => return Ok(()),
                Err(error) => match to.stamp(pool).await? {
                    Some(existing) => existing,
                    None => return Err(error),
                },
            }
        } else {
            match to.stamp(pool).await? {
                Some(existing) => existing,
                None => return to.create_dir(pool).await,
            }
        };
        if self.policy == Policy::Ask && !resume {
            return Err(Conflict {
                current: None,
                existing,
                incoming: meta.clone(),
            }
            .into());
        }
        ensure!(
            existing.kind == Kind::Folder,
            "A file blocks the folder {}",
            to.label()
        );
        Ok(())
    }
}
