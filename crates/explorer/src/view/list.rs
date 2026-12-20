//! All four layouts draw the same virtual list. Only icons pack several items into a line.
use super::{Host, Key, Look, State, columns, grid, lines::Lines, row};
use crate::{Folder, folder::Mode};
use gpui::{prelude::*, *};
use kit::Hint;
use std::ops::Range;

pub(super) fn draw<H: Host>(
    folder: &Folder,
    key: Key,
    look: &Look,
    state: &State,
    ghosts: usize,
    cx: &Context<H>,
) -> impl IntoElement + use<H> {
    let count = folder.rows() + ghosts;
    let (id, total, inset) = match folder.mode() {
        Mode::Icons => {
            let fit = grid::across(look.width);
            state.across.set(fit);
            ("tiles", count.div_ceil(fit), 8.)
        }
        Mode::Columns => ("column", count, 4.),
        Mode::List | Mode::Tree => ("rows", count, 4.),
    };
    uniform_list(
        (id, key),
        total,
        cx.processor(move |host, range, _, cx| visible(host, key, range, cx)),
    )
    .track_scroll(&state.list)
    .size_full()
    .pt(px(inset))
}

fn visible<H: Host>(host: &H, key: Key, range: Range<usize>, cx: &Context<H>) -> Vec<AnyElement> {
    let Some(folder) = host.folder(key) else {
        return Vec::new();
    };
    let look = host.look(key);
    let lines = Lines::new(folder, host.ghosts(key));
    let item = |at| lines.resolve(at, |index, entry| host.mark(key, index, entry));
    if folder.mode() == Mode::Icons {
        return grid::rows(range, lines.count(), &look, |at, width| {
            let shown = item(at);
            let tile = grid::tile(&shown, width, &look, host, key);
            row::react(tile, &shown, key, folder, &look, cx)
        });
    }

    let details = look.details.fitting(look.width);
    let compact = folder.mode() == Mode::Columns;
    range
        .take_while(|&at| at < lines.count())
        .map(|at| {
            let shown = item(at);
            let shape = if compact {
                columns::compact(&shown, &look).into_div()
            } else {
                row::draw(&shown, &lines, at, key, &look, details, cx)
            };
            let name = &shown.entry.name;
            let row = row::react(shape, &shown, key, folder, &look, cx).when(
                shown.mark.application.is_none()
                    && !compact
                    && look.name_hints
                    && name.chars().count() > 24,
                |s| s.hint(name.clone(), look.palette),
            );
            kit::slot(row).into_any_element()
        })
        .collect()
}
