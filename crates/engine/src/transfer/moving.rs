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

impl Manifest {
    fn record(&self, item: Publication) {
        self.0.lock().unwrap().get_or_insert_default().push(item);
    }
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
        manifest.record(Publication {
            from: task.from.clone(),
            to: task.to.clone(),
            source: source.clone(),
            saved: Saved::File(saved),
        });
        Ok(())
    }

    pub(super) fn made_directory(&self, from: Node, to: Node, source: Stamp, children: usize) {
        if let Some(manifest) = self.movement.get() {
            manifest.record(Publication {
                from,
                to,
                source,
                saved: Saved::Directory { children },
            });
        }
    }
}

impl Publication {
    async fn remove_original(&self, pool: &Pool, progress: &Progress) -> Result<()> {
        progress.check()?;
        if self.source.kind == Kind::Folder {
            return self.from.remove_empty(pool).await;
        }
        // Earlier reviews may be stale by the time this file is reached.
        self.review(pool, progress).await?;
        progress.check()?;
        self.from.remove_file(pool).await
    }

    async fn review(&self, pool: &Pool, progress: &Progress) -> Result<()> {
        let (original, copy) = tokio::try_join!(self.from.stamp(pool), self.to.stamp(pool))?;
        ensure!(
            original.as_ref() == Some(&self.source),
            "{} changed during the move.",
            self.from.name()
        );
        let matches = match &self.saved {
            Saved::File(saved) if copy.as_ref() == Some(saved) => {
                // Remote clocks can miss same-size edits within one second.
                let source = (&self.from, &self.source);
                let target = (&self.to, saved);
                progress.same_file(source, target, pool, None, None).await?
            }
            Saved::File(_) => false,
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
        // The last item is removed first. Its file check already runs immediately
        // before unlink, so even a single-file move needs only one final read.
        for (index, item) in items.iter().enumerate() {
            if index + 1 == items.len() && matches!(item.saved, Saved::File(_)) {
                break;
            }
            progress.check()?;
            item.review(pool, progress).await?;
        }
        // Parents are recorded before their children. Never recurse here.
        for item in items.into_iter().rev() {
            item.remove_original(pool, progress).await?;
        }
        Ok(())
    }
}

impl Node {
    async fn remove_empty(&self, pool: &Pool) -> Result<()> {
        match self {
            Self::Local(path) => Ok(tokio::fs::remove_dir(path).await?),
            Self::Remote(_, path) => self.remote(pool)?.remove(path, true).await,
        }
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

    #[tokio::test]
    async fn an_edit_after_preflight_prevents_unlinking_the_original() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (task, src, dest) = crate::transfer::tests::local_copy(&dir);
        let pool = Pool::new();
        fs::write(&src, b"saved")?;
        fs::write(&dest, b"saved")?;
        let source = task.from.file(&pool).await?;
        let timestamp = source.modified.unwrap();
        let item = Publication {
            source,
            saved: Saved::File(task.to.file(&pool).await?),
            from: task.from,
            to: task.to,
        };
        let progress = Progress::default();
        item.review(&pool, &progress).await?;

        // Simulate an edit while the rest of the tree is being reviewed.
        fs::write(&src, b"edits")?;
        fs::File::options()
            .write(true)
            .open(&src)?
            .set_modified(timestamp)?;
        assert_eq!(item.from.file(&pool).await?, item.source);
        assert!(item.remove_original(&pool, &progress).await.is_err());
        assert_eq!(fs::read(src)?, b"edits");
        Ok(())
    }
}
