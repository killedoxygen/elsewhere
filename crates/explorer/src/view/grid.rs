//! A folder as icons: the same objects, larger, a few to a line.
use super::{Host, Key, Look, row};
use crate::Kind;
use gpui::{prelude::*, *};
use kit::{col, label, object, row as line};
use std::ops::Range;

/// A tile is never narrower than this; what is left over is shared among them.
const TILE: f32 = 104.;
pub(super) const TILE_HEIGHT: f32 = 84.;
const EDGE: f32 = 6.;

/// How many tiles fit across a folder of this width.
pub(super) fn across(width: f32) -> usize {
    (((width - 2. * EDGE) / TILE).floor() as usize).max(1)
}

pub(super) fn draw<H: Host>(
    host: &mut H,
    key: Key,
    look: &Look,
    cx: &Context<H>,
) -> impl IntoElement + use<H> {
    let state = host.state(key);
    let fit = across(look.width);
    state.across.set(fit);
    let handle = state.list.clone();
    let rows = host.folder(key).map_or(0, |folder| folder.rows());
    uniform_list(
        ("tiles", key),
        rows.div_ceil(fit),
        cx.processor(move |host, range: Range<usize>, _, cx| lines(host, key, range, cx)),
    )
    .track_scroll(&handle)
    .size_full()
    .pt(px(8.))
}

fn lines<H: Host>(host: &H, key: Key, range: Range<usize>, cx: &Context<H>) -> Vec<AnyElement> {
    let Some(folder) = host.folder(key) else {
        return Vec::new();
    };
    let look = host.look(key);
    let p = look.palette;
    let fit = across(look.width);
    let width = (look.width - 2. * EDGE) / fit as f32;
    let rows = folder.rows();
    let chosen = folder.selected.len();
    range
        .map(|n| {
            let mut tiles = line()
                .w_full()
                .h(px(TILE_HEIGHT))
                .px(px(EDGE))
                .items_start();
            for index in (n * fit..(n + 1) * fit).filter(|&i| i < rows) {
                let entry = folder.at(index);
                let mark = host.mark(key, index, entry);
                let selected = folder.selected.contains(&index);
                let faint = entry.hidden || mark.dim || look.stale;
                let picture = host
                    .picture(key, index, entry)
                    .map(|image| {
                        // The whole picture, however it is proportioned.
                        img(image)
                            .w(px(72.))
                            .h(px(46.))
                            .object_fit(ObjectFit::Contain)
                            .into_any_element()
                    })
                    .unwrap_or_else(|| {
                        object(row::icon(entry, look.local))
                            .size(px(46.))
                            .into_any_element()
                    });
                let tile = col()
                    .w(px(width - 4.))
                    .h(px(TILE_HEIGHT - 4.))
                    .mx(px(2.))
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .gap(px(5.))
                    .rounded(px(8.))
                    .when(selected, |t| {
                        t.bg(if look.active {
                            p.selected
                        } else {
                            p.selected_idle
                        })
                    })
                    .when(!selected, |t| t.hover(move |style| style.bg(p.hover)))
                    .when(faint, |t| t.opacity(0.5))
                    .child(picture)
                    .child(
                        label(entry.name.clone())
                            .max_w(px(width - 16.))
                            .text_size(px(12.5)),
                    )
                    .id(("tile", index));
                let dragging: SharedString = if selected && chosen > 1 {
                    format!("{chosen} items").into()
                } else {
                    entry.name.clone().into()
                };
                tiles = tiles.child(row::interact(
                    tile,
                    key,
                    index,
                    selected,
                    folder.generation,
                    dragging,
                    entry.kind == Kind::Folder,
                    &look,
                    cx,
                ));
            }
            tiles.into_any_element()
        })
        .collect()
}
