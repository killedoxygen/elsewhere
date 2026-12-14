//! Looking below a folder for names that match.
use crate::model::PaneId;
use crate::model::{Event, Model};
use anyhow::Result;
use engine::{search, transfer::Node};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
};

pub struct Search {
    pub root: Node,
    pub pattern: String,
    pub result: Option<Result<()>>,
    pub rows: Vec<(Node, explorer::Entry)>,
    pub scanned: usize,
    pub tab: super::TabId,
    pub(in crate::model) id: u64,
    cancel: Arc<AtomicBool>,
}

impl Drop for Search {
    fn drop(&mut self) {
        self.cancel.store(true, Relaxed);
    }
}

impl Model {
    pub fn find(&mut self, side: PaneId, pattern: glob::Pattern) {
        let Some(root) = self.node(side) else { return };
        let path = root.clone();
        let pool = self.pool.clone();
        let send = self.send.clone();
        let hidden = self.pane(side).show_hidden;
        let id = fastrand::u64(..);
        let text = pattern.as_str().to_owned();
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        self.runtime.spawn(async move {
            let result = search::find(
                path,
                &pool,
                pattern,
                hidden,
                |batch| {
                    send.send(Event::Found(id, batch));
                    true
                },
                || stopped.load(Relaxed),
            )
            .await;
            send.send(Event::SearchFinished(id, result));
        });
        self.search = Some(Search {
            root,
            pattern: text,
            result: None,
            id,
            rows: Vec::new(),
            scanned: 0,
            tab: self.folders.front(side).id,
            cancel,
        });
    }
}
