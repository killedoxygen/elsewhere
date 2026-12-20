//! A folder as icons: the same objects, larger, a few to a line. A tile says the same
//! things a row does, in the line under its name.
use super::{Host, Key, Look, Mark, Target, lines::Shown};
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

pub(super) fn rows(
    range: Range<usize>,
    total: usize,
    look: &Look,
    draw: impl Fn(usize, f32) -> Stateful<Div>,
) -> Vec<AnyElement> {
    let fit = across(look.width);
    let width = (look.width - 2. * EDGE) / fit as f32;
    range
        .map(|n| {
            let tiles = n * fit..((n + 1) * fit).min(total);
            flex()
                .w_full()
                .h(px(TILE_HEIGHT))
                .px(px(EDGE))
                .items_start()
                .children(tiles.map(|at| draw(at, width)))
                .into_any_element()
        })
        .collect()
}

/// What a tile says under its name: how far along, what it is waiting for, how it
/// compares. One line, the same place a row keeps its note and its columns.
fn caption(mark: &Mark, look: &Look) -> Option<Div> {
    let p = look.palette;
    let (words, ink): (SharedString, Rgba) = if mark.amount.is_some() || mark.when.is_some() {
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
pub(super) fn tile(item: &Shown<'_>, width: f32, look: &Look, host: &impl Host, key: Key) -> Div {
    let entry = item.entry;
    let mark = &item.mark;
    let picture = match item.target {
        Target::Row(index) => host.picture(key, index, entry),
        Target::Ghost(_) => None,
    };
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
        Some(field) => {
            kit::line::name_field(flex().w(px(width - 16.)), field.clone(), p).into_any_element()
        }
        None => label(entry.name.clone())
            .max_w(px(width - 16.))
            .text_ellipsis_middle()
            .text_size(px(12.5))
            .into_any_element(),
    };
    let held = mark.fill.is_some();
    let mut tile = col()
        .relative()
        .w(px(width - 4.))
        .h(px(TILE_HEIGHT - 4.))
        .mx(px(2.))
        .flex_none()
        .items_center()
        .pt(px(7.))
        .gap(px(4.))
        .rounded(px(kit::radius::CONTROL))
        .overflow_hidden();
    tile = if item.selected {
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
    tile.child(
        div()
            .relative()
            .when(faint, |shown| shown.opacity(0.5))
            .child(shown)
            .when_some(mark.application.as_ref(), |v, app| {
                v.child(app.badge(20., look, item.selected))
            }),
    )
    .child(name)
    // The line is kept whether or not it says anything, so names stay level.
    .child(
        flex()
            .h(px(16.))
            .max_w(px(width - 16.))
            .children(caption(mark, look)),
    )
}
