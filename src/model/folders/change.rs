//! Changing what is in a folder: new folders, new names, permissions, removal.
use crate::model::{Event, Model, PaneId, undo::Changes};
use anyhow::{Context, Result, ensure};
use engine::{
    files::Edit,
    transfer::{Node, Pool},
};
use explorer::Location;
use std::sync::Arc;

/// One change made to every selected item.
pub enum BatchEdit {
    /// The exact old and new paths confirmed in the rename sheet.
    Rename(Vec<(String, String)>),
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

    pub fn plan_rename(&self, find: &str, with: &str) -> Result<BatchEdit> {
        let changes = self.renamed(find, with);
        ensure!(!changes.is_empty(), "None of the names contain that.");
        ensure!(
            changes
                .iter()
                .all(|(_, new)| self.root.descend(new).is_ok()),
            "One of the new names is not a name a file can have."
        );
        Ok(BatchEdit::Rename(changes))
    }

    /// Check the live filesystem for every change before making the first edit.
    async fn check_renames(&self, changes: &[(String, String)], pool: &Pool) -> Result<()> {
        let mut destinations = std::collections::HashSet::new();
        for (old, new) in changes {
            let dest = self.root.descend(new)?;
            ensure!(
                dest.stamp(pool).await?.is_none(),
                "{} already exists",
                dest.name()
            );
            ensure!(
                self.root.descend(old)?.stamp(pool).await?.is_some(),
                "{old} no longer exists"
            );
            destinations.insert(new);
        }
        ensure!(
            destinations.len() == changes.len(),
            "Two of the new names would be the same."
        );
        Ok(())
    }

    async fn apply(&self, op: BatchEdit, pool: &Pool, changes: &mut Changes) -> Result<()> {
        let stopped = |name: &str, index: usize, total: usize| {
            format!("Stopped at {name} after {index} of {total} changes")
        };
        match op {
            BatchEdit::Rename(renames) => {
                self.check_renames(&renames, pool).await?;
                let remote = self
                    .root
                    .host()
                    .and_then(|host| pool.get(host))
                    .map(Arc::as_ref);
                for (index, (old, new)) in renames.iter().enumerate() {
                    let folder = self.container(old)?.location();
                    let rename = Edit::Rename(split(old).1.to_owned(), split(new).1.to_owned());
                    changes
                        .edit(&folder, remote, rename)
                        .await
                        .with_context(|| stopped(old, index, renames.len()))?;
                }
            }
            BatchEdit::Permissions(mode) => {
                for name in &self.names {
                    self.root.descend(name)?.check_permissions(pool).await?;
                }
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
        self.edit_in(folder, vec![op]);
    }

    pub fn take_many(&mut self, folder: Node, sources: impl Iterator<Item = Location>) {
        let target = folder.location();
        let edits = sources
            .filter(|from| from.parent().as_ref() != Some(&target))
            .map(Edit::Take)
            .collect();
        self.edit_in(folder, edits);
    }

    fn edit_in(&mut self, folder: Node, ops: Vec<Edit>) {
        if ops.is_empty() {
            return;
        }
        let conn = folder.host().and_then(|host| self.pool.get(host)).cloned();
        self.changes.begin();
        let send = self.send.clone();
        self.dispatch(async move {
            let mut changes = Changes::default();
            let dir = folder.location();
            let mut result = Ok(());
            let mut sources = std::collections::HashSet::new();
            for op in ops {
                if let Edit::Take(from) = &op
                    && let Some(parent) = from.parent()
                {
                    sources.insert(Node::from_location(
                        &parent,
                        folder.host().unwrap_or_default(),
                    ));
                }
                result = changes.edit(&dir, conn.as_deref(), op).await;
                if result.is_err() {
                    break;
                }
            }
            for parent in sources {
                send.send(Event::Edited(parent, Ok(())));
            }
            send.send(Event::EditDone(changes));
            Event::Edited(folder, result)
        });
    }

    /// Remove the items: to the trash when they are here and `trash` is asked for,
    /// otherwise for good.
    pub fn remove(&mut self, items: &Selection, trash: bool) {
        if trash && let Node::Local(root) = &items.root {
            let root = Location::Local(root.clone());
            let paths = items
                .names
                .iter()
                .map(|name| {
                    let Location::Local(path) = root.descend(name)? else {
                        unreachable!()
                    };
                    Ok(path)
                })
                .collect::<Result<_>>();
            return match paths {
                Ok(paths) => self.trash(paths),
                Err(e) => self.notice(e.to_string()),
            };
        }
        for (path, kind) in items.names.iter().zip(&items.kinds) {
            // The change is made in the folder the item is listed in, by its own name.
            let folder = match items.container(path) {
                Ok(folder) => folder,
                Err(e) => return self.notice(e.to_string()),
            };
            let name = split(path).1.to_owned();
            self.edit(folder, Edit::Delete(name, *kind));
        }
    }

    pub fn edit_many(&mut self, items: Arc<Selection>, op: BatchEdit) {
        let pool = self.pool.clone();
        self.changes.begin();
        let send = self.send.clone();
        self.dispatch(async move {
            let mut changes = Changes::default();
            let result = items.apply(op, &pool, &mut changes).await;
            send.send(Event::EditDone(changes));
            Event::Edited(items.root.clone(), result)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn renaming_several_preflights_every_path_before_the_first_change() -> Result<()> {
        let dir = tempfile::tempdir()?;
        for name in ["launch-a", "launch-b", "other"] {
            std::fs::write(dir.path().join(name), name)?;
        }
        let items = Selection {
            root: Node::Local(dir.path().into()),
            names: vec!["launch-a".into(), "launch-b".into(), "other".into()],
            kinds: vec![explorer::Kind::File; 3],
        };
        assert_eq!(items.renamed("launch-", "new-").len(), 2);
        let plan = items.plan_rename("launch-", "new-")?;
        std::fs::write(dir.path().join("new-b"), "late arrival")?;
        assert!(
            items
                .apply(plan, &Pool::new(), &mut Changes::default())
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(dir.path().join("new-b"))?, b"late arrival");
        assert!(items.plan_rename("launch-", "../").is_err());
        assert!(dir.path().join("launch-a").exists());
        assert!(items.plan_rename("zz", "x").is_err());
        items
            .apply(
                items.plan_rename("launch-", "ok-")?,
                &Pool::new(),
                &mut Changes::default(),
            )
            .await?;
        assert_eq!(std::fs::read(dir.path().join("ok-b"))?, b"launch-b");
        assert!(dir.path().join("other").exists());
        Ok(())
    }

    #[tokio::test]
    async fn duplicate_targets_leave_both_sources_intact() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let items = Selection {
            root: Node::Local(dir.path().into()),
            names: vec!["old-a".into(), "old-old-a".into()],
            kinds: vec![explorer::Kind::File; 2],
        };
        for name in &items.names {
            std::fs::write(dir.path().join(name), name)?;
        }
        let plan = items.plan_rename("old-", "")?;
        assert!(
            items
                .apply(plan, &Pool::new(), &mut Changes::default())
                .await
                .is_err()
        );
        assert!(!dir.path().join("a").exists());
        for name in &items.names {
            assert_eq!(std::fs::read_to_string(dir.path().join(name))?, *name);
        }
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
        items
            .apply(
                items.plan_rename("main", "index")?,
                &Pool::new(),
                &mut Changes::default(),
            )
            .await?;
        assert_eq!(std::fs::read(dir.path().join("src/index.ts"))?, b"deep");
        assert_eq!(std::fs::read(dir.path().join("main.ts"))?, b"top");
        assert_eq!(
            items.container("src/main.ts")?,
            Node::Local(dir.path().join("src"))
        );
        Ok(())
    }
}
