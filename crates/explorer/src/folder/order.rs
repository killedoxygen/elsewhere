//! One sort key for indexed listings, open branches and incoming entries.
use super::{Branch, Column};
use crate::{Entry, Kind};
use std::sync::Arc;

/// The main index lends its cached names. A branch computes each name
/// once while sorting and can then drop the keys.
pub(super) fn key<S: Ord>(
    e: &Entry,
    column: Column,
    folders_first: bool,
    folded: S,
    extension: Option<S>,
) -> impl Ord {
    (
        folders_first && e.kind != Kind::Folder,
        (column == Column::Size).then_some(e.size),
        (column == Column::Modified).then_some(e.modified),
        extension,
        folded,
        &e.name,
    )
}

fn fresh(e: &Entry, column: Column, folders_first: bool) -> impl Ord {
    let extension = (column == Column::Kind).then(|| e.extension());
    key(e, column, folders_first, e.name.to_lowercase(), extension)
}

pub(super) fn compare(
    a: &Entry,
    b: &Entry,
    column: Column,
    folders_first: bool,
) -> std::cmp::Ordering {
    fresh(a, column, folders_first).cmp(&fresh(b, column, folders_first))
}

/// The cached order lives exactly as long as its listing.
#[derive(Default)]
pub struct BranchListing {
    pub entries: Arc<Vec<Entry>>,
    pub order: Arc<Vec<usize>>,
    by: Option<(Column, bool, bool)>,
    descending: bool,
}

impl BranchListing {
    pub(super) fn new(entries: Vec<Entry>) -> Self {
        Self {
            entries: Arc::new(entries),
            ..Self::default()
        }
    }
}

impl Branch {
    pub(super) fn sort(
        &mut self,
        column: Column,
        folders_first: bool,
        show_hidden: bool,
        descending: bool,
    ) {
        let Branch::Ready(list) = self else { return };
        let entries = &list.entries;
        let by = (column, folders_first, show_hidden);
        if list.by != Some(by) {
            let mut rows: Vec<_> = (0..entries.len())
                .filter(|&i| show_hidden || !entries[i].hidden)
                .collect();
            rows.sort_by_cached_key(|&i| fresh(&entries[i], column, folders_first));
            list.order = Arc::new(rows);
            list.by = Some(by);
            list.descending = false;
        }
        if list.descending != descending {
            let rows = Arc::make_mut(&mut list.order);
            let folders = super::partition(rows, folders_first, |i| &entries[i]);
            rows[..folders].reverse();
            rows[folders..].reverse();
            list.descending = descending;
        }
    }
}
