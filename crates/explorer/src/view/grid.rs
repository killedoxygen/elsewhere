//! A folder as icons: the same objects, larger, a few to a line. A tile says the same
//! things a row does, in the line under its name.
use super::{
    Ghost, Host, Key, Look, Mark, Target,
    lines::{Line, Lines},
    row,
};
use crate::Entry;
use gpui::{prelude::*, *};
use kit::{col, label, object, progress_fill, row as flex};
use std::ops::Range;

/// A tile is never narrower than this; what is left over is shared among them.
const TILE: f32 = 104.;
/// A tile holds the object, the name, and one line for what is true of the file.
const TILE_HEIGHT: f32 = 100.;
const EDGE: f32 = 6.;

/// How many tiles fit across a folder of this width.
pub(super) fn across(width: f32) -> usize {
    (((width - 2. * EDGE) / TILE).floor() as usize).max(1)
}

pub(super) fn draw<H: Host>(
    host: &mut H,
    key: Key,
    look: &Look,
    ghosts: Vec<Ghost>,
    cx: &Context<H>,
) -> impl IntoElement + use<H> {
    let state = host.state(key);
    let fit = across(look.width);
    state.across.set(fit);
    let handle = state.list.clone();
    let tiles = host
        .folder(key)
        .map_or(0, |folder| folder.rows() + ghosts.len());
    uniform_list(
        ("tiles", key),
        tiles.div_ceil(fit),
        cx.processor(move |host, range: Range<usize>, _, cx| lines(host, key, range, cx)),
    )
    .track_scroll(&handle)
    .size_full()
    .pt(px(8.))
}

/// What a tile says under its name: how far along, what it is waiting for, how it
/// compares. One line, the same place a row keeps its note and its columns.
fn caption(mark: &Mark, look: &Look) -> Option<Div> {
    let p = look.palette;
    let (words, ink): (SharedString, Rgba) = if !mark.answers.is_empty() {
        ("Asking".into(), p.accent)
    } else if mark.amount.is_some() || mark.when.is_some() {
        let said: Vec<&str> = [mark.amount.as_deref(), mark.when.as_deref()]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect();
        (
            said.join("  ").into(),
            if mark.moving { p.accent } else { p.ink_3 },
        )
    } else {
        (
            mark.note.clone()?,
            if mark.alarm { p.accent } else { p.ink_3 },
        )
    };
    Some(label(words).text_size(px(11.5)).text_color(ink))
}

/// One tile: the object or the picture, the name or the field it is typed in, and the
/// line under it.
#[allow(clippy::too_many_arguments)]
fn tile(
    entry: &Entry,
    mark: &Mark,
    picture: Option<std::sync::Arc<RenderImage>>,
    selected: bool,
    width: f32,
    look: &Look,
) -> Div {
    let p = look.palette;
    let faint = entry.hidden || mark.dim || look.stale;
    let shown = match picture {
        // The whole picture, however it is proportioned.
        Some(image) => {
            let size = image.size(0);
            let (w, h) = (size.width.0 as f32, size.height.0 as f32);
            let scale = (72. / w).min(46. / h);
            flex()
                .items_center()
                .justify_center()
                .w(px(72.))
                .h(px(46.))
                .overflow_hidden()
                .child(
                    img(image)
                        .w(px(w * scale))
                        .h(px(h * scale))
                        .object_fit(ObjectFit::Contain),
                )
                .into_any_element()
        }
        None => object(super::object_for(&entry.name, entry.kind, look.local))
            .size(px(46.))
            .into_any_element(),
    };
    let name = match &mark.field {
        Some(field) => flex()
            .w(px(width - 16.))
            .h(px(22.))
            .px(px(5.))
            .rounded(px(5.))
            .border_1()
            .border_color(p.accent)
            .bg(p.surface)
            .child(field.clone()),
        None => label(entry.name.clone())
            .max_w(px(width - 16.))
            .text_size(px(12.5)),
    };
    let held = !mark.answers.is_empty() || mark.fill.is_some();
    let mut tile = col()
        .relative()
        .w(px(width - 4.))
        .h(px(TILE_HEIGHT - 4.))
        .mx(px(2.))
        .flex_none()
        .items_center()
        .pt(px(7.))
        .gap(px(4.))
        .rounded(px(8.))
        .overflow_hidden();
    tile = if selected {
        tile.bg(if look.active {
            p.selected
        } else {
            p.selected_idle
        })
    } else if held {
        tile.bg(p.selected_idle)
    } else if mark.flash > 0. {
        tile.bg(p.surface.blend(Rgba {
            a: mark.flash.clamp(0., 1.),
            ..p.selected
        }))
    } else {
        tile.hover(move |style| style.bg(p.hover))
    };
    if let Some((id, share)) = mark.fill {
        tile = tile.child(progress_fill(id, share, p.selected, look.reduce_motion));
    }
    tile.child(div().when(faint, |shown| shown.opacity(0.5)).child(shown))
        .child(name)
        // The line is kept whether or not it says anything, so names stay level.
        .child(
            flex()
                .h(px(16.))
                .max_w(px(width - 16.))
                .children(caption(mark, look)),
        )
}

fn lines<H: Host>(host: &H, key: Key, range: Range<usize>, cx: &Context<H>) -> Vec<AnyElement> {
    let Some(folder) = host.folder(key) else {
        return Vec::new();
    };
    let look = host.look(key);
    let fit = across(look.width);
    let width = (look.width - 2. * EDGE) / fit as f32;
    let mut ghosts = host.ghosts(key);
    let placed = Lines::new(folder, &mut ghosts);
    let rows = folder.rows();
    let total = placed.count(rows);
    let chosen = folder.selected.len();
    range
        .map(|n| {
            let mut tiles = flex()
                .w_full()
                .h(px(TILE_HEIGHT))
                .px(px(EDGE))
                .items_start();
            for at in (n * fit..(n + 1) * fit).filter(|&at| at < total) {
                tiles = tiles.child(match placed.resolve(at) {
                    Line::Ghost(index, _) => {
                        let ghost = &ghosts[index];
                        row::react(
                            tile(&ghost.entry, &ghost.mark, None, false, width, &look),
                            &ghost.entry,
                            key,
                            Target::Ghost(ghost.id),
                            false,
                            folder.generation,
                            SharedString::default(),
                            &look,
                            cx,
                        )
                    }
                    Line::Row(index) => {
                        let entry = folder.at(index);
                        let selected = folder.selected.contains(&index);
                        row::react(
                            tile(
                                entry,
                                &host.mark(key, index, entry),
                                host.picture(key, index, entry),
                                selected,
                                width,
                                &look,
                            ),
                            entry,
                            key,
                            Target::Row(index),
                            selected,
                            folder.generation,
                            row::dragging(entry, selected, chosen),
                            &look,
                            cx,
                        )
                    }
                });
            }
            tiles.into_any_element()
        })
        .collect()
}
