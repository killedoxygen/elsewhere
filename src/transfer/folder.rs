use super::{Conflict, Engine, Node, Policy, Progress, Stamp, Transfer};
use crate::files::Kind;
use anyhow::{Context, Result, ensure};
use std::sync::{Arc, atomic::Ordering::Relaxed};
use tokio::task::JoinSet;

pub const PARALLEL_FILES: usize = 10;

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
        let mut todo = vec![(self.from.clone(), self.to.clone())];
        let mut tasks = JoinSet::<Result<()>>::new();
        // Drain active writes on failure. Dropping an in-flight close can leave
        // a handle open on the server while the user is already retrying.
        let result = async {
            while let Some((from, to)) = todo.pop() {
                progress.check()?;
                if let Some(existing) = to.stamp(&engine.pool).await? {
                    if self.policy == Policy::Ask && !self.resume {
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
                } else {
                    to.create_dir(&engine.pool).await?
                }
                for entry in from.list(&engine.pool).await? {
                    progress.check()?;
                    let src = from.child(&entry.name)?;
                    let dst = to.child(&entry.name)?;
                    match entry.kind {
                        Kind::Folder => todo.push((src, dst)),
                        Kind::File => {
                            if tasks.len() >= PARALLEL_FILES {
                                tasks.join_next().await.unwrap()??;
                            }
                            let mut child = Transfer::new(src, dst, Kind::File);
                            child.id = self.id;
                            child.resume = self.resume;
                            child.policy = if self.resume && self.policy == Policy::Ask {
                                Policy::Continue
                            } else {
                                self.policy
                            };
                            let worker = engine.clone();
                            let meter = progress.clone();
                            tasks.spawn(async move {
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
        while let Some(out) = tasks.join_next().await {
            if complete.is_ok() {
                complete = out?;
            }
        }
        // A conflict inside a resumed tree belongs to the folder job.
        // Never present a single-file replacement as consent for the whole tree.
        if complete.as_ref().is_err_and(|e| e.is::<Conflict>())
            && self.resume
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
}
