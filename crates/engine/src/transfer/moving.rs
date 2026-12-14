//! A move may remove only the entries published by this uninterrupted copy.
//! The record is deliberately in memory. Reopening a job can finish its copy
//! but cannot authorize a deletion in a later session.
use super::{Node, Policy, Pool, Progress, Stamp, Transfer};
use anyhow::{Context, Result, ensure};
use explorer::Kind;
use std::sync::{Mutex, atomic::Ordering::Relaxed};

#[derive(Default)]
pub(super) struct Manifest(Mutex<Option<Vec<Publication>>>);

struct Publication {
    from: Node,
    to: Node,
    source: Stamp,
    saved: Saved,
}

enum Saved {
    File(Stamp),
    Directory { children: usize },
}

impl Progress {
    pub fn prepare_move(&self) {
        self.verify.store(true, Relaxed);
        self.movement.get_or_init(Manifest::default);
    }

    pub(super) async fn published(
        &self,
        task: &Transfer,
        source: &Stamp,
        pool: &Pool,
    ) -> Result<()> {
        let Some(manifest) = self.movement.get() else {
            return Ok(());
        };
        let saved = task.to.file(pool).await?;
        manifest
            .0
            .lock()
            .unwrap()
            .get_or_insert_default()
            .push(Publication {
                from: task.from.clone(),
                to: task.to.clone(),
                source: source.clone(),
                saved: Saved::File(saved),
            });
        Ok(())
    }

    pub(super) fn made_directory(&self, from: Node, to: Node, source: Stamp, children: usize) {
        if let Some(manifest) = self.movement.get() {
            manifest
                .0
                .lock()
                .unwrap()
                .get_or_insert_default()
                .push(Publication {
                    from,
                    to,
                    saved: Saved::Directory { children },
                    source,
                });
        }
    }
}

impl Publication {
    async fn review(&self, pool: &Pool, progress: Option<&Progress>) -> Result<()> {
        let (original, copy) = tokio::try_join!(self.from.stamp(pool), self.to.stamp(pool))?;
        ensure!(
            original.as_ref() == Some(&self.source),
            "{} changed during the move.",
            self.from.name()
        );
        let matches = match &self.saved {
            Saved::File(saved) => {
                if copy.as_ref() != Some(saved) {
                    false
                } else if let Some(progress) = progress {
                    // Remote clocks often have one-second precision. A same-size edit
                    // can pass both metadata checks while other files are copying.
                    progress
                        .same_file(
                            (&self.from, &self.source),
                            (&self.to, saved),
                            pool,
                            None,
                            None,
                        )
                        .await?
                } else {
                    true
                }
            }
            Saved::Directory { children } => {
                ensure!(
                    !self
                        .from
                        .storage(pool)
                        .is_some_and(|s| s.protocol == crate::address::service::Protocol::WebDav),
                    "WebDAV does not provide non-recursive folder deletion."
                );
                ensure!(
                    self.from.list(pool).await?.len() == *children,
                    "The contents of {} changed during the move.",
                    self.from.name()
                );
                copy.is_some_and(|s| s.kind == Kind::Folder)
            }
        };
        ensure!(matches, "The copy of {} changed.", self.from.name());
        Ok(())
    }
}

impl Transfer {
    /// Check the entire set before the first unlink. Folder removal is
    /// nonrecursive so anything that arrived during the copy stays put.
    pub async fn finish_move(&self, pool: &Pool, progress: &Progress) -> Result<()> {
        let items = progress
            .movement
            .get()
            .and_then(|m| m.0.lock().unwrap().take())
            .context("No move to finish.")?;
        progress.check()?;
        ensure!(
            self.policy == Policy::Ask && !self.resume && progress.skipped.load(Relaxed) == 0,
            "The original was kept because some items may have been skipped."
        );
        ensure!(
            items.iter().any(|i| i.from == self.from && i.to == self.to),
            "Incomplete move."
        );
        ensure!(
            items.iter().filter(|i| i.source.kind == Kind::File).count() as u64
                == progress.verified.load(Relaxed),
            "Some copies could not be verified."
        );
        for item in &items {
            progress.check()?;
            item.review(pool, Some(progress)).await?;
        }
        progress.check()?;
        // Parents are recorded before their children. Never recurse here.
        for item in items.into_iter().rev() {
            progress.check()?;
            if item.source.kind == Kind::Folder {
                item.from.remove_empty(pool).await?;
            } else {
                item.review(pool, None).await?;
                progress.check()?;
                item.from.remove_file(pool).await?;
            }
        }
        Ok(())
    }
}

impl Node {
    async fn remove_empty(&self, pool: &Pool) -> Result<()> {
        match self {
            Self::Local(path) => tokio::fs::remove_dir(path).await?,
            Self::Remote(_, path) => match self.storage(pool) {
                Some(provider) => provider.remove(path, true).await?,
                None => self.fs(pool)?.remove_dir(path.as_str()).await?,
            },
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transfer::Engine;
    use std::{fs, sync::Arc};
    use tokio::sync::Semaphore;

    #[tokio::test]
    async fn only_complete_uninterrupted_moves_remove_originals() -> Result<()> {
        let engine = Engine {
            pool: Pool::new(),
            slots: Arc::new(Semaphore::new(2)),
        };
        for case in [
            "success",
            "link",
            "conflict",
            "merge",
            "cancel",
            "edited",
            "same-size",
            "missing",
            "extra",
        ] {
            let tmp = tempfile::tempdir()?;
            let src = tmp.path().join("source");
            let dest = tmp.path().join("dest");
            fs::create_dir_all(src.join("folder"))?;
            fs::write(src.join("folder/note"), "original")?;
            fs::write(src.join("other"), "keep too")?;
            if case == "link" {
                #[cfg(unix)]
                std::os::unix::fs::symlink("other", src.join("link"))?;
                #[cfg(not(unix))]
                continue;
            }
            let mut task = Transfer::new(
                Node::Local(src.clone()),
                Node::Local(dest.clone()),
                Kind::Folder,
            );
            if matches!(case, "merge" | "conflict") {
                fs::create_dir(&dest)?;
            }
            if case == "merge" {
                task.policy = Policy::SkipExisting;
            }
            let progress = Arc::new(Progress::default());
            progress.prepare_move();
            let copy = task.run(engine.clone(), progress.clone()).await;
            if case == "conflict" {
                assert!(copy.unwrap_err().is::<crate::transfer::Conflict>());
            } else {
                copy?;
            }
            match case {
                "cancel" => progress.cancel.store(true, Relaxed),
                "same-size" => {
                    let file = src.join("folder/note");
                    let date = file.metadata()?.modified()?;
                    fs::write(&file, b"new data")?;
                    fs::File::options()
                        .write(true)
                        .open(file)?
                        .set_modified(date)?;
                }
                "edited" => fs::write(src.join("folder/note"), "edited")?,
                "missing" => fs::remove_file(dest.join("other"))?,
                "extra" => fs::write(src.join("late"), "new")?,
                _ => (),
            }
            let result = task.finish_move(&engine.pool, &progress).await;
            if case == "success" {
                result?;
                assert!(!src.exists());
                assert_eq!(fs::read(dest.join("folder/note"))?, b"original");
            } else {
                assert!(result.is_err(), "{case}");
                assert!(src.join("folder/note").exists(), "{case}");
                assert!(src.join("other").exists(), "{case}");
            }
        }
        Ok(())
    }
}
