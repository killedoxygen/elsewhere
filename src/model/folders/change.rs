//! Changing what is in a folder: new folders, new names, permissions, removal.
use crate::model::PaneId;
use crate::model::{Event, Model};
use anyhow::{Context, Result, ensure};
use engine::{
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
    /// Each item's path under the root. In a tree that can be several names deep.
    pub names: Vec<String>,
    /// What each item is, in the same order.
    pub kinds: Vec<explorer::Kind>,
}

/// The folder part and the name part of a path under a root.
fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

impl Selection {
    /// The folder an item is listed in: the root, or a folder under it.
    fn container(&self, path: &str) -> Result<Node> {
        match split(path).0 {
            "" => Ok(self.root.clone()),
            folder => self.root.descend(folder),
        }
    }

    /// The folder every item is listed in when they share one, and the root otherwise.
    pub fn listed_in(&self) -> Node {
        let mut folders = self.names.iter().map(|path| split(path).0);
        match folders.next() {
            Some(first) if !first.is_empty() && folders.all(|folder| folder == first) => self
                .root
                .descend(first)
                .unwrap_or_else(|_| self.root.clone()),
            _ => self.root.clone(),
        }
    }

    /// What each path would become, for the ones whose own name would change. Only the
    /// name is rewritten, never the folders above it.
    pub fn renamed(&self, find: &str, with: &str) -> Vec<(String, String)> {
        if find.is_empty() {
            return Vec::new();
        }
        self.names
            .iter()
            .filter_map(|path| {
                let (folder, name) = split(path);
                name.contains(find).then(|| {
                    let new = name.replace(find, with);
                    let new = if folder.is_empty() {
                        new
                    } else {
                        format!("{folder}/{new}")
                    };
                    (path.clone(), new)
                })
            })
            .collect()
    }

    async fn apply(&self, op: BatchEdit, pool: &Pool) -> Result<()> {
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
            let dest = self.container(new)?.child(split(new).1)?;
            ensure!(
                dest.stamp(pool).await?.is_none(),
                "{} already exists",
                dest.name()
            );
            ensure!(
                self.root.descend(old)?.stamp(pool).await?.is_some(),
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
                self.root.descend(name)?.check_permissions(pool).await?;
            }
        }
        let stopped = |name: &str, index: usize, total: usize| {
            format!("Stopped at {name} after {index} of {total} changes")
        };
        match op {
            BatchEdit::Rename { .. } => {
                for (index, (old, new)) in renames.iter().enumerate() {
                    let folder = self.container(old)?.location();
                    let rename = Edit::Rename(split(old).1.to_owned(), split(new).1.to_owned());
                    files::edit(&folder, remote, rename)
                        .await
                        .with_context(|| stopped(old, index, renames.len()))?;
                }
            }
            BatchEdit::Permissions(mode) => {
                for (index, name) in self.names.iter().enumerate() {
                    self.root
                        .descend(name)?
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
    /// The selection of the folder in front, as a prompt will act on it. Each item is
    /// named by its path under that folder, so one chosen deep in a tree stays itself.
    pub fn selected_items(&self, side: PaneId) -> Option<Arc<Selection>> {
        let (names, kinds) = self
            .pane(side)
            .selected_paths()
            .into_iter()
            .map(|(path, entry)| (path, entry.kind))
            .unzip();
        Some(Arc::new(Selection {
            root: self.node(side)?,
            names,
            kinds,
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
    pub fn remove(&mut self, items: &Selection, trash: bool) {
        let here = items.root.host().is_none();
        if here && trash {
            self.binned = items
                .names
                .iter()
                .filter_map(|path| match items.root.descend(path).ok()? {
                    Node::Local(path) => Some(path),
                    Node::Remote(..) => None,
                })
                .collect();
        }
        for (path, kind) in items.names.iter().zip(&items.kinds) {
            // The change is made in the folder the item is listed in, by its own name.
            let folder = match items.container(path) {
                Ok(folder) => folder,
                Err(e) => return self.notice(e.to_string()),
            };
            let name = split(path).1.to_owned();
            let edit = if here && trash {
                Edit::Trash(name)
            } else {
                Edit::Delete(name, *kind)
            };
            self.edit(folder, edit);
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
            kinds: vec![explorer::Kind::File; 3],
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

    #[tokio::test]
    async fn an_item_chosen_deep_in_a_tree_is_changed_where_it_is() -> Result<()> {
        let dir = tempfile::tempdir()?;
        std::fs::create_dir(dir.path().join("src"))?;
        // The same name at the top must be left alone.
        std::fs::write(dir.path().join("main.ts"), "top")?;
        std::fs::write(dir.path().join("src/main.ts"), "deep")?;
        let items = Selection {
            root: Node::Local(dir.path().into()),
            names: vec!["src/main.ts".into()],
            kinds: vec![explorer::Kind::File],
        };
        assert_eq!(
            items.renamed("main", "index"),
            [("src/main.ts".to_owned(), "src/index.ts".to_owned())]
        );
        items.apply(rename("main", "index"), &Pool::new()).await?;
        assert_eq!(std::fs::read(dir.path().join("src/index.ts"))?, b"deep");
        assert_eq!(std::fs::read(dir.path().join("main.ts"))?, b"top");
        assert_eq!(
            items.container("src/main.ts")?,
            Node::Local(dir.path().join("src"))
        );
        Ok(())
    }
}
