//! Looking below a folder for names that match.
use crate::model::{Event, Model};
use anyhow::Result;
use engine::{Side, search, transfer::Node};
use explorer::Kind;

pub struct Search {
    pub root: Node,
    pub pattern: String,
    pub result: Option<Result<Vec<(Node, Kind)>>>,
    pub(in crate::model) id: u64,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Search {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub const MAX_RESULTS: usize = 200;

impl Model {
    pub fn find(&mut self, side: Side, pattern: glob::Pattern) {
        let Some(root) = self.node(side) else { return };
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
