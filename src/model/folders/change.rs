//! Changing what is in a folder: new folders, new names, permissions, removal.
use crate::model::{Event, Model};
use anyhow::{Context, Result, ensure};
use engine::{
    Side,
    files::{self, Edit},
    transfer::{Node, Pool},
};
use std::sync::Arc;

/// One change made to every selected item.
pub enum BatchEdit {
    /// Replace part of each name.
    Rename {
        find: String,
        with: String,
    },
    Permissions(u32),
}

/// The items a prompt is about, fixed when the prompt opened.
pub struct Selection {
    pub root: Node,
    pub names: Vec<String>,
}

impl Selection {
    /// What each name would become, for the ones that would change.
    pub fn renamed(&self, find: &str, with: &str) -> Vec<(String, String)> {
        if find.is_empty() {
            return Vec::new();
        }
        self.names
            .iter()
            .filter(|name| name.contains(find))
            .map(|name| (name.clone(), name.replace(find, with)))
            .collect()
    }

    async fn apply(&self, op: BatchEdit, pool: &Pool) -> Result<()> {
        let path = self.root.location();
        let remote = self
            .root
            .host()
            .and_then(|host| pool.get(host))
            .map(Arc::as_ref);
        let renames = match &op {
            BatchEdit::Rename { find, with } => {
                ensure!(!find.is_empty(), "Say which part of the names to replace.");
                let renames = self.renamed(find, with);
                ensure!(!renames.is_empty(), "None of the names contain “{find}”.");
                renames
            }
            BatchEdit::Permissions(_) => Vec::new(),
        };
        // Preflight every intended change before making the first edit.
        for (old, new) in &renames {
            let dest = self.root.child(new)?;
            ensure!(
                dest.stamp(pool).await?.is_none(),
                "{} already exists",
                dest.name()
            );
            ensure!(
                self.root.child(old)?.stamp(pool).await?.is_some(),
                "{old} no longer exists"
            );
        }
        ensure!(
            renames
                .iter()
                .map(|(_, new)| new)
                .collect::<std::collections::HashSet<_>>()
                .len()
                == renames.len(),
            "Two of the new names would be the same."
        );
        if let BatchEdit::Permissions(_) = op {
            for name in &self.names {
                self.root.child(name)?.check_permissions(pool).await?;
            }
        }
        let stopped = |name: &str, index: usize, total: usize| {
            format!("Stopped at {name} after {index} of {total} changes")
        };
        match op {
            BatchEdit::Rename { .. } => {
                for (index, (old, new)) in renames.iter().enumerate() {
                    files::edit(&path, remote, Edit::Rename(old.clone(), new.clone()))
                        .await
                        .with_context(|| stopped(old, index, renames.len()))?;
                }
            }
            BatchEdit::Permissions(mode) => {
                for (index, name) in self.names.iter().enumerate() {
                    self.root
                        .child(name)?
                        .chmod(pool, mode)
                        .await
                        .with_context(|| stopped(name, index, self.names.len()))?;
                }
            }
        }
        Ok(())
    }
}

impl Model {
    /// The selection of the folder in front, as a prompt will act on it.
    pub fn selected_items(&self, side: Side) -> Option<Arc<Selection>> {
        Some(Arc::new(Selection {
            root: self.node(side)?,
            names: self
                .pane(side)
                .selection()
                .map(|e| e.name.clone())
                .collect(),
        }))
    }

    /// Make one change in a folder, then let every tab showing it read it again.
    pub fn edit(&mut self, folder: Node, op: Edit) {
        let conn = folder.host().and_then(|host| self.pool.get(host)).cloned();
        let send = self.send.clone();
        self.runtime.spawn(async move {
            let result = files::edit(&folder.location(), conn.as_deref(), op).await;
            send.send(Event::Edited(folder, result));
        });
    }

    /// Remove the items: to the trash when they are here and `trash` is asked for,
    /// otherwise for good.
    pub fn remove(&mut self, items: &Selection, kinds: &[explorer::Kind], trash: bool) {
        let here = items.root.host().is_none();
        if here && trash {
            self.binned = items
                .names
                .iter()
                .filter_map(|name| match items.root.child(name).ok()? {
                    Node::Local(path) => Some(path),
                    Node::Remote(..) => None,
                })
                .collect();
        }
        for (name, kind) in items.names.iter().zip(kinds) {
            let edit = if here && trash {
                Edit::Trash(name.clone())
            } else {
                Edit::Delete(name.clone(), *kind)
            };
            self.edit(items.root.clone(), edit);
        }
    }

    /// Put back what was last moved to the trash.
    pub fn restore(&mut self) {
        let paths = std::mem::take(&mut self.binned);
        if paths.is_empty() {
            return;
        }
        let folders: std::collections::BTreeSet<_> = paths
            .iter()
            .filter_map(|path| path.parent().map(|p| p.to_owned()))
            .collect();
        let send = self.send.clone();
        self.runtime.spawn_blocking(move || {
            let result = files::restore(&paths);
            for folder in folders {
                let outcome = match &result {
                    Ok(()) => Ok(()),
                    Err(e) => Err(anyhow::anyhow!("{e:#}")),
                };
                send.send(Event::Edited(Node::Local(folder), outcome));
            }
        });
    }

    pub fn edit_many(&mut self, items: Arc<Selection>, op: BatchEdit) {
        let pool = self.pool.clone();
        let send = self.send.clone();
        self.runtime.spawn(async move {
            let result = items.apply(op, &pool).await;
            send.send(Event::Edited(items.root.clone(), result));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rename(find: &str, with: &str) -> BatchEdit {
        BatchEdit::Rename {
            find: find.into(),
            with: with.into(),
        }
    }

    #[tokio::test]
    async fn renaming_several_preflights_every_path_before_the_first_change() -> Result<()> {
        let dir = tempfile::tempdir()?;
        for name in ["launch-a", "launch-b", "new-b", "other"] {
            std::fs::write(dir.path().join(name), name)?;
        }
        let items = Selection {
            root: Node::Local(dir.path().into()),
            names: vec!["launch-a".into(), "launch-b".into(), "other".into()],
        };
        assert_eq!(items.renamed("launch-", "new-").len(), 2);
        assert!(
            items
                .apply(rename("launch-", "new-"), &Pool::new())
                .await
                .is_err()
        );
        assert!(dir.path().join("launch-a").exists());
        assert!(items.apply(rename("zz", "x"), &Pool::new()).await.is_err());
        items.apply(rename("launch-", "ok-"), &Pool::new()).await?;
        assert_eq!(std::fs::read(dir.path().join("ok-b"))?, b"launch-b");
        assert!(dir.path().join("other").exists());
        Ok(())
    }
}
