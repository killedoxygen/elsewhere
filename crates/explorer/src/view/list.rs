//! A folder as rows: flat, or with folders opened in place.
use super::{
    Ghost, Host, Key, Target,
    lines::{Line, Lines},
    row,
};
use crate::folder::Mode;
use gpui::{prelude::*, *};
use std::ops::Range;

pub(super) fn draw<H: Host>(
    host: &mut H,
    key: Key,
    ghosts: Vec<Ghost>,
    cx: &Context<H>,
) -> impl IntoElement + use<H> {
    let handle = host.state(key).list.clone();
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
    let tree = folder.mode() == Mode::Tree;
    let chosen = folder.selected.len();
    let chosen_at = |row: usize| row < rows && folder.selected.contains(&row);
    range
        .filter(|&line| line < lines.count(rows))
        .map(|line| match lines.resolve(line) {
            Line::Ghost(index, depth) => {
                let ghost = &ghosts[index];
                row::draw(
                    row::Shown {
                        entry: &ghost.entry,
                        target: Target::Ghost(ghost.id),
                        depth,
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
                        && line.is_some_and(|l| lines.is_row(l))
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
                        dragging: row::dragging(entry, selected, chosen),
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
