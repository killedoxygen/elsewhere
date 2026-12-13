//! The headings over a folder: what each column is, which one orders the rows, and beside
//! Name a few words about the folder as it stands.
use super::{Details, Host, Intent, Key};
use crate::{
    Folder,
    folder::{Column, Mode},
};
use gpui::{prelude::*, *};
use kit::{Icon, STRONG, caption, format, glyph, metric, row};

/// What the folder says about itself when the host has nothing more telling.
pub fn summary(folder: &Folder) -> String {
    if !folder.selected.is_empty() {
        let bytes = folder.selected_bytes();
        let chosen = format!("{} selected", folder.selected.len());
        return if bytes > 0 {
            format!("{chosen}, {}", format::bytes(bytes))
        } else {
            chosen
        };
    }
    if folder.loading && folder.entries.is_empty() {
        return "reading".into();
    }
    if !folder.search.is_empty() {
        return format!("{} of {}", folder.visible.len(), folder.total());
    }
    format::count(folder.visible.len(), "item", "items")
}

pub fn headings<H: Host>(host: &H, key: Key, cx: &Context<H>) -> Div {
    let look = host.look(key);
    let p = look.palette;
    let Some(folder) = host.folder(key) else {
        return row().h(px(metric::CAPTIONS)).flex_none();
    };
    let details = match folder.mode() {
        Mode::Columns => Details {
            size: false,
            modified: false,
            kind: false,
            permissions: false,
        },
        _ => look.details.fitting(look.width),
    };
    let heading = |column: Column, name: &'static str| {
        let ordering = folder.column == column && !look.fixed_order;
        row()
            .id(name)
            .flex_none()
            .child(caption(name, p))
            .when(ordering, |r| {
                let arrow = if folder.descending {
                    Icon::SortDown
                } else {
                    Icon::SortUp
                };
                r.child(glyph(arrow, p.ink_3).size(px(18.)))
            })
            .when(!look.fixed_order, |r| {
                r.cursor_pointer()
                    .hover(move |r| r.text_color(p.ink))
                    .on_click(cx.listener(move |host, _, w, cx| {
                        host.act(key, Intent::Sort(column), w, cx);
                        cx.notify()
                    }))
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |host, e: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    host.act(key, Intent::Order { at: e.position }, w, cx);
                    cx.notify()
                }),
            )
    };
    let words = look
        .summary
        .clone()
        .unwrap_or_else(|| summary(folder).into());
    let strong = look.summary_strong || (!folder.selected.is_empty() && look.active);
    // Sizes are set against the right of their column, as numbers are; the rest read
    // from the left.
    let aside = |column, name, width: f32, numeric: bool| {
        row()
            .w(px(width))
            .flex_none()
            .when(numeric, |r| r.justify_end())
            .child(heading(column, name))
    };
    row()
        .h(px(metric::CAPTIONS))
        .flex_none()
        .border_b_1()
        .border_color(p.line)
        .pl(px(16.))
        .pr(px(14.))
        .gap(px(8.))
        .child(heading(Column::Name, "Name"))
        .child(
            row()
                .flex_1()
                .justify_end()
                .overflow_hidden()
                .child(caption(words, p).when(strong, |c| c.text_color(p.ink).font_weight(STRONG))),
        )
        .when(details.kind, |r| {
            r.child(aside(Column::Kind, "Kind", Details::KIND, false))
        })
        .when(details.size, |r| {
            r.child(aside(Column::Size, "Size", Details::SIZE, true))
        })
        .when(details.modified, |r| {
            r.child(aside(
                Column::Modified,
                "Modified",
                Details::MODIFIED,
                false,
            ))
        })
        .when(details.permissions, |r| {
            r.child(
                row()
                    .w(px(Details::PERMISSIONS))
                    .flex_none()
                    .child(caption("Permissions", p)),
            )
        })
}
