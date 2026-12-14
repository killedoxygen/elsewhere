//! The one order a folder keeps, for listings too small or too rare to index.
use super::{Branch, Column, Location};
use crate::{Entry, Kind};
use std::sync::Arc;
use std::{cmp::Ordering, time::SystemTime};

type Key = (
    bool,
    Option<u64>,
    Option<Option<SystemTime>>,
    Option<String>,
    String,
    String,
);

fn key(e: &Entry, column: Column, folders_first: bool) -> Key {
    (
        folders_first && e.kind != Kind::Folder,
        (column == Column::Size).then_some(e.size),
        (column == Column::Modified).then_some(e.modified),
        (column == Column::Kind).then(|| e.extension()),
        e.name.to_lowercase(),
        e.name.clone(),
    )
}

/// Agrees with the index: folders first when asked, then the column, then the folded name.
pub(super) fn compare(a: &Entry, b: &Entry, column: Column, folders_first: bool) -> Ordering {
    key(a, column, folders_first).cmp(&key(b, column, folders_first))
}

/// A branch is independent of the current name filter and of its neighbours.
/// Keep its order until the listing or one of its ordering options changes.
#[derive(Default)]
pub(super) struct Branches {
    by: Option<(Column, bool, bool)>,
    descending: bool,
    rows: std::collections::HashMap<Location, Arc<Vec<usize>>>,
}

impl Branches {
    pub fn get(&self, at: &Location) -> Option<Arc<Vec<usize>>> {
        self.rows.get(at).cloned()
    }
    pub fn keep(&mut self, near: &[Location]) {
        self.rows.retain(|at, _| near.contains(at))
    }
    pub fn forget(&mut self, at: &Location) {
        self.rows.remove(at);
    }

    pub fn sync(
        &mut self,
        branches: &std::collections::HashMap<Location, Branch>,
        column: Column,
        folders_first: bool,
        show_hidden: bool,
        descending: bool,
    ) {
        let by = (column, folders_first, show_hidden);
        if self.by != Some(by) {
            self.rows.clear();
            self.by = Some(by);
        }
        for (at, branch) in branches {
            let Branch::Ready(entries) = branch else {
                continue;
            };
            let mut flip = descending != self.descending;
            let order = if let Some(order) = self.rows.get_mut(at) {
                order
            } else {
                let mut order: Vec<usize> = (0..entries.len())
                    .filter(|&i| show_hidden || !entries[i].hidden)
                    .collect();
                order.sort_by_cached_key(|&i| key(&entries[i], column, folders_first));
                flip = descending;
                self.rows
                    .entry(at.clone())
                    .or_insert_with(|| Arc::new(order))
            };
            if flip {
                let order = Arc::make_mut(order);
                let folders = if folders_first {
                    order.partition_point(|&i| entries[i].kind == Kind::Folder)
                } else {
                    0
                };
                order[..folders].reverse();
                order[folders..].reverse();
            }
        }
        self.descending = descending;
    }
}
