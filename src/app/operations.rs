use super::*;
use crate::{
    files::{self, Edit},
    workspace::search,
};
use anyhow::{Context, ensure};

pub enum BatchEdit {
    Prefix(String),
    Permissions(u32),
}

pub struct Selection {
    pub side: Side,
    pub root: Node,
    pub names: Vec<String>,
}

impl Selection {
    pub fn description(&self) -> String {
        if let [name] = self.names.as_slice() {
            format!("“{name}”")
        } else {
            format!("{} items", self.names.len())
        }
    }
    async fn apply(&self, op: BatchEdit, pool: &Pool) -> Result<()> {
        let path = self.root.location();
        let remote = self
            .root
            .host()
            .and_then(|host| pool.get(host))
            .map(Arc::as_ref);
        // Preflight every intended change before making the first edit.
        for name in &self.names {
            let item = self.root.child(name)?;
            match &op {
                BatchEdit::Prefix(prefix) => {
                    ensure!(!prefix.is_empty(), "Enter a prefix");
                    let dest = self.root.child(&format!("{prefix}{name}"))?;
                    ensure!(
                        dest.stamp(pool).await?.is_none(),
                        "{} already exists",
                        dest.name()
                    );
                    ensure!(
                        item.stamp(pool).await?.is_some(),
                        "{} no longer exists",
                        item.name()
                    );
                }
                BatchEdit::Permissions(_) => item.check_permissions(pool).await?,
            }
        }
        for (index, name) in self.names.iter().enumerate() {
            match &op {
                BatchEdit::Prefix(prefix) => {
                    files::edit(
                        &path,
                        remote,
                        Edit::Rename(name.clone(), format!("{prefix}{name}")),
                    )
                    .await
                }
                BatchEdit::Permissions(mode) => self.root.child(name)?.chmod(pool, *mode).await,
            }
            .with_context(|| {
                format!(
                    "Stopped at {name} after {index} of {} changes",
                    self.names.len()
                )
            })?;
        }
        Ok(())
    }
}

pub struct Search {
    pub root: Node,
    pub pattern: String,
    pub result: Option<Result<Vec<(Node, Kind)>>>,
    pub(super) id: u64,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Search {
    fn drop(&mut self) {
        self.task.abort();
    }
}
pub const MAX_RESULTS: usize = 200;
impl App {
    pub fn selected_items(&self, side: Side) -> Arc<Selection> {
        Arc::new(Selection {
            side,
            root: self.node(side),
            names: self
                .pane(side)
                .selection()
                .map(|e| e.name.clone())
                .collect(),
        })
    }
    pub fn edit_many(&mut self, items: Arc<Selection>, op: BatchEdit) {
        if self.node(items.side) != items.root {
            self.notice("Folder changed. Select the items again.");
            return;
        }
        let pool = self.pool.clone();
        let send = self.send.clone();
        self.runtime.spawn(async move {
            let result = items.apply(op, &pool).await;
            send.send(Event::Edited(
                items.side,
                items.root.host().unwrap_or_default().into(),
                items.root.location(),
                result,
            ));
        });
    }
    pub fn find(&mut self, side: Side, pattern: glob::Pattern) {
        let root = self.node(side);
        let path = root.clone();
        let pool = self.pool.clone();
        let send = self.send.clone();
        let hidden = self.pane(side).show_hidden;
        let id = fastrand::u64(..);
        let text = pattern.as_str().to_owned();
        let task = self.runtime.spawn(async move {
            let mut rows = Vec::new();
            let result = search::find(
                path,
                &pool,
                pattern,
                hidden,
                |node, entry| {
                    rows.push((node.clone(), entry.kind));
                    rows.len() <= MAX_RESULTS
                },
                || false,
            )
            .await
            .map(|()| rows);
            send.send(Event::Found(id, result));
        });
        self.search = Some(Search {
            root,
            pattern: text,
            result: None,
            id,
            task,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn prefix_preflights_every_path_before_renaming() -> Result<()> {
        let dir = tempfile::tempdir()?;
        for name in ["a", "b", "new-b"] {
            std::fs::write(dir.path().join(name), name)?;
        }
        let items = Selection {
            root: Node::Local(dir.path().into()),
            side: Side::Local,
            names: vec!["a".into(), "b".into()],
        };
        assert!(
            items
                .apply(BatchEdit::Prefix("new-".into()), &Pool::new())
                .await
                .is_err()
        );
        assert!(dir.path().join("a").exists());
        items
            .apply(BatchEdit::Prefix("ok-".into()), &Pool::new())
            .await?;
        assert_eq!(std::fs::read(dir.path().join("ok-b"))?, b"b");
        Ok(())
    }
}
