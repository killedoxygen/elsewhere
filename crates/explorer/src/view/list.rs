//! A folder as rows: flat, or with folders opened in place.
use super::{Ghost, Host, Key, State, Target, row};
use crate::Folder;
use gpui::{prelude::*, *};
use std::ops::Range;

/// Ghosts sit among the rows where they will sort. This says which of the two a drawn
/// line is, without building a merged list of a folder that may hold a million rows.
pub(super) struct Lines {
    /// The line each ghost is drawn on, in order.
    at: Vec<usize>,
}

pub(super) enum Line {
    Row(usize),
    Ghost(usize),
}

impl Lines {
    pub fn new(folder: &Folder, ghosts: &mut [Ghost]) -> Self {
        let mut slots: Vec<(usize, usize)> = ghosts
            .iter()
            .enumerate()
            .map(|(i, ghost)| (folder.row_of(folder.slot(&ghost.entry)), i))
            .collect();
        slots.sort();
        // Reorder the ghosts to match, so the nth ghost is the nth one drawn.
        let order: Vec<usize> = slots.iter().map(|&(_, i)| i).collect();
        let mut sorted: Vec<Ghost> = order.iter().map(|&i| ghosts[i].clone()).collect();
        ghosts.swap_with_slice(&mut sorted);
        Self {
            at: slots
                .iter()
                .enumerate()
                .map(|(n, &(row, _))| row + n)
                .collect(),
        }
    }

    pub fn count(&self, rows: usize) -> usize {
        rows + self.at.len()
    }

    pub fn resolve(&self, line: usize) -> Line {
        match self.at.binary_search(&line) {
            Ok(ghost) => Line::Ghost(ghost),
            Err(before) => Line::Row(line - before),
        }
    }
}

pub(super) fn draw<H: Host>(
    host: &mut H,
    key: Key,
    ghosts: Vec<Ghost>,
    cx: &Context<H>,
) -> impl IntoElement + use<H> {
    let state: &State = host.state(key);
    let handle = state.list.clone();
    let total = host
        .folder(key)
        .map_or(0, |folder| folder.rows() + ghosts.len());
    uniform_list(
        ("rows", key),
        total,
        cx.processor(move |host, range: Range<usize>, _, cx| lines(host, key, range, cx)),
    )
    .track_scroll(&handle)
    .size_full()
    .pt(px(4.))
}

fn lines<H: Host>(host: &H, key: Key, range: Range<usize>, cx: &Context<H>) -> Vec<AnyElement> {
    let Some(folder) = host.folder(key) else {
        return Vec::new();
    };
    let look = host.look(key);
    let details = look.details.fitting(look.width);
    let mut ghosts = host.ghosts(key);
    let lines = Lines::new(folder, &mut ghosts);
    let rows = folder.rows();
    let tree = folder.mode() == crate::folder::Mode::Tree;
    let chosen = folder.selected.len();
    let chosen_at = |row: usize| row < rows && folder.selected.contains(&row);
    range
        .filter(|&line| line < lines.count(rows))
        .map(|line| match lines.resolve(line) {
            Line::Ghost(index) => {
                let ghost = &ghosts[index];
                row::draw(
                    row::Shown {
                        entry: &ghost.entry,
                        target: Target::Ghost(ghost.id),
                        depth: 0,
                        tree,
                        unfolded: None,
                        selected: false,
                        above: false,
                        below: false,
                        mark: ghost.mark.clone(),
                        generation: folder.generation,
                        dragging: SharedString::default(),
                    },
                    key,
                    &look,
                    details,
                    cx,
                )
            }
            Line::Row(index) => {
                let entry = folder.at(index);
                let selected = chosen_at(index);
                // A ghost between two chosen rows keeps their fills apart.
                let beside = |other: Option<usize>, line: Option<usize>| {
                    selected
                        && other.is_some_and(chosen_at)
                        && line.is_some_and(|l| matches!(lines.resolve(l), Line::Row(_)))
                };
                row::draw(
                    row::Shown {
                        entry,
                        target: Target::Row(index),
                        depth: folder.depth(index),
                        tree,
                        unfolded: folder.unfolded(index),
                        selected,
                        above: beside(index.checked_sub(1), line.checked_sub(1)),
                        below: beside(Some(index + 1), Some(line + 1)),
                        mark: host.mark(key, index, entry),
                        generation: folder.generation,
                        dragging: if selected && chosen > 1 {
                            format!("{chosen} items").into()
                        } else {
                            entry.name.clone().into()
                        },
                    },
                    key,
                    &look,
                    details,
                    cx,
                )
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Ghost, Line, Lines};
    use crate::{Entry, Folder, Kind, Location, folder::Nav, view::Mark};

    fn entry(name: &str) -> Entry {
        Entry {
            name: name.into(),
            kind: Kind::File,
            size: 0,
            modified: None,
            hidden: false,
            target: None,
            permissions: None,
        }
    }

    #[test]
    fn ghosts_are_drawn_where_they_will_sort() {
        let path = Location::Remote("/".into());
        let mut folder = Folder::new(path.clone());
        folder.loaded(Nav::Refresh, path, vec![entry("b"), entry("d")]);
        let ghost = |id, name: &str| Ghost {
            id,
            entry: entry(name),
            mark: Mark::default(),
        };
        let mut ghosts = vec![ghost(1, "e"), ghost(2, "a"), ghost(3, "c")];
        let lines = Lines::new(&folder, &mut ghosts);
        assert_eq!(lines.count(folder.rows()), 5);
        let drawn: Vec<String> = (0..5)
            .map(|line| match lines.resolve(line) {
                Line::Row(row) => folder.at(row).name.clone(),
                Line::Ghost(index) => ghosts[index].entry.name.to_uppercase(),
            })
            .collect();
        assert_eq!(drawn, ["A", "b", "C", "d", "E"]);
    }
}
