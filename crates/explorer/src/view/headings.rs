//! The headings over a folder: what each column is, which one orders the rows, and beside
//! Name a few words about the folder as it stands.
use super::{Details, Edge, Host, Intent, Key, Resize};
use crate::{
    Folder,
    folder::{Column, Mode},
};
use gpui::{prelude::*, *};
use kit::{Icon, Palette, STRONG, caption, format, glyph, metric, row};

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

/// The words beside Name, set against the columns. They are said in clauses, and a
/// clause that does not fit whole is left out rather than cut short: "3 would arrive,
/// 1 is already here" becomes "3 would arrive" in a narrow folder.
fn said(words: &str, strong: bool, p: Palette) -> Div {
    const LINE: f32 = 16.;
    let mut clauses = row()
        .flex_1()
        .min_w_0()
        .h(px(LINE))
        .line_height(px(LINE))
        .flex_wrap()
        .content_start()
        .justify_end()
        .overflow_hidden()
        .text_size(px(11.5))
        .text_color(if strong { p.ink } else { p.ink_3 })
        .when(strong, |c| c.font_weight(STRONG));
    for (i, clause) in words.split(", ").enumerate() {
        let clause: SharedString = if i == 0 {
            clause.to_owned().into()
        } else {
            format!(", {clause}").into()
        };
        clauses = clauses.child(div().flex_none().max_w_full().truncate().child(clause));
    }
    clauses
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
            widths: look.details.widths,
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
    let handle = |edge| {
        let width = look.width;
        div()
            .absolute()
            .left(px(-8.))
            .w(px(8.))
            .h(px(metric::CAPTIONS))
            .cursor(CursorStyle::ResizeLeftRight)
            .hover(move |style| style.bg(p.hover))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |host, e: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    let drag = Resize::start(key, edge, e.position.x.into(), details, width);
                    host.act(key, Intent::Resize(drag), w, cx);
                }),
            )
    };
    let aside = |column, name, edge, numeric: bool| {
        let width = details.widths.get(edge);
        row()
            .w(px(width))
            .flex_none()
            .when(numeric, |r| r.justify_end())
            .relative()
            .child(heading(column, name))
            .child(handle(edge))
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
        .child(said(&words, strong, p))
        .when(details.kind, |r| {
            r.child(aside(Column::Kind, "Kind", Edge::Kind, false))
        })
        .when(details.size, |r| {
            r.child(aside(Column::Size, "Size", Edge::Size, true))
        })
        .when(details.modified, |r| {
            r.child(aside(Column::Modified, "Modified", Edge::Modified, false))
        })
        .when(details.permissions, |r| {
            r.child(
                row()
                    .relative()
                    .w(px(details.widths.get(Edge::Permissions)))
                    .child(handle(Edge::Permissions))
                    .flex_none()
                    .child(caption("Permissions", p)),
            )
        })
}
