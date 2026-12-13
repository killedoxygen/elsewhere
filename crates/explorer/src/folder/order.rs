//! The one order a folder keeps, for listings too small or too rare to index.
use super::Column;
use crate::{Entry, Kind};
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

/// Positions of `entries` in display order. Turning the order round reverses folders and
/// files each within their own part, as the index does.
pub(super) fn ordered(
    entries: &[Entry],
    column: Column,
    descending: bool,
    folders_first: bool,
    show_hidden: bool,
) -> Vec<usize> {
    let mut order: Vec<usize> = (0..entries.len())
        .filter(|&i| show_hidden || !entries[i].hidden)
        .collect();
    order.sort_by_cached_key(|&i| key(&entries[i], column, folders_first));
    if descending {
        let folders = if folders_first {
            order.partition_point(|&i| entries[i].kind == Kind::Folder)
        } else {
            0
        };
        order[..folders].reverse();
        order[folders..].reverse();
    }
    order
}
