//! Permission changes take a fixed snapshot. Applying the snapshot cannot
//! pick up new files, and runs from the leaves up to preserve directory access.
use super::{Node, Pool, Stamp};
use anyhow::{Context, Result, ensure};
use explorer::Kind;
use std::collections::{HashMap, HashSet};

pub struct Plan {
    entries: Vec<(Node, Stamp)>,
    pub skipped: usize,
    by_mode: HashMap<u32, usize>,
}

impl Plan {
    pub fn count(&self) -> usize {
        self.entries.len()
    }

    pub fn changes(&self, mode: u32) -> usize {
        self.count() - self.by_mode.get(&mode).copied().unwrap_or_default()
    }

    pub async fn prepare(
        roots: Vec<Node>,
        pool: &Pool,
        canceled: impl Fn() -> bool,
    ) -> Result<Self> {
        let mut pending: Vec<_> = roots.into_iter().map(|n| (n, 0)).collect();
        let mut seen = HashSet::new();
        let mut plan = Self {
            entries: vec![],
            skipped: 0,
            by_mode: HashMap::new(),
        };
        while let Some((node, depth)) = pending.pop() {
            ensure!(!canceled(), "Canceled");
            if !seen.insert(node.clone()) {
                continue;
            }
            ensure!(depth < 128, "Folder tree exceeds 128 levels.");
            ensure!(
                node.storage(pool).is_none() && (cfg!(unix) || node.host().is_some()),
                "Permissions are available on SFTP and Unix files."
            );
            let stamp = node
                .stamp(pool)
                .await?
                .context("An item disappeared. Check the selection again.")?;
            match stamp.kind {
                Kind::Folder => {
                    for entry in node.list(pool).await? {
                        ensure!(!canceled(), "Canceled");
                        let child = node.child(&entry.name)?;
                        // A file listing already contains its stamp. Only a
                        // directory needs LSTAT before we descend into it.
                        if entry.kind == Kind::Folder {
                            pending.push((child, depth + 1));
                        } else if seen.insert(child.clone()) {
                            if entry.kind == Kind::File {
                                plan.entries.push((
                                    child,
                                    Stamp {
                                        kind: Kind::File,
                                        size: entry.size,
                                        modified: entry.modified,
                                        mode: entry.permissions,
                                    },
                                ));
                            } else {
                                plan.skipped += 1;
                            }
                        }
                    }
                }
                Kind::File => (),
                _ => {
                    plan.skipped += 1;
                    continue;
                }
            }
            plan.entries.push((node, stamp));
        }
        for (_, stamp) in &plan.entries {
            if let Some(mode) = stamp.mode {
                *plan.by_mode.entry(mode).or_default() += 1;
            }
        }
        // Tree selections can contain both a folder and one of its children.
        plan.entries.sort_by_key(|(node, _)| match node {
            Node::Local(path) => path.components().count(),
            Node::Remote(_, path) => path.matches('/').count(),
        });
        Ok(plan)
    }

    pub async fn apply(&self, pool: &Pool, mode: u32) -> Result<()> {
        ensure!(mode <= 0o777, "Invalid permissions.");
        for (node, stamp) in &self.entries {
            ensure!(
                node.stamp(pool).await?.as_ref() == Some(stamp),
                "{} changed. Review permissions again.",
                node.name()
            );
        }
        for (i, (node, stamp)) in self.entries.iter().rev().enumerate() {
            if stamp.mode != Some(mode) {
                node.chmod(pool, mode).await.with_context(|| {
                    format!(
                        "Stopped at {} after {i} of {} items.",
                        node.name(),
                        self.count()
                    )
                })?;
            }
        }
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };

    #[tokio::test]
    async fn review_counts_hidden_files_once_and_rejects_replaced_items() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("inside");
        let outside = temp.path().join("other");
        fs::write(&outside, "untouched")?;
        fs::create_dir(&root)?;
        let file = root.join(".hidden");
        fs::write(&file, "contents")?;
        symlink(&outside, root.join("link"))?;
        let pool = Pool::new();
        let roots = vec![Node::Local(root.clone()), Node::Local(file.clone())];
        let plan = Plan::prepare(roots.clone(), &pool, || false).await?;
        assert_eq!((plan.count(), plan.skipped), (2, 1));
        assert_eq!(plan.changes(0), 2);
        let before = fs::metadata(&outside)?.permissions();
        fs::write(&file, "edited")?;
        assert!(plan.apply(&pool, 0o700).await.is_err());
        let next = Plan::prepare(roots, &pool, || false).await?;
        next.apply(&pool, 0o700).await?;
        for entry in [&file, &root] {
            assert_eq!(fs::metadata(entry)?.permissions().mode() & 0o777, 0o700);
        }
        assert_eq!(before, fs::metadata(&outside)?.permissions());
        Ok(())
    }
}
