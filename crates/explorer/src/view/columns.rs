//! A folder as columns: its parents to the left, and to the right the inside of whatever
//! is selected, or what the selected file is.
use super::{Host, Intent, Key, Look, row};
use crate::{
    Entry, Kind, Location,
    folder::{Branch, Folder},
};
use gpui::{prelude::*, *};
use kit::{Icon, STRONG, col, detail, format, glyph, label, metric, object, row as line};
use std::ops::Range;

const COLUMN: f32 = 190.;
/// The column that says what a file is.
const ABOUT: f32 = 210.;

pub(super) fn draw<H: Host>(
    host: &mut H,
    key: Key,
    look: &Look,
    cx: &Context<H>,
) -> impl IntoElement + use<H> {
    let p = look.palette;
    let folder = host.folder(key).expect("drawn folders exist");
    let state = host.state(key);
    // The folder itself and what it leads to always show; parents take what is left.
    let room = ((look.width - COLUMN - ABOUT) / COLUMN).floor().max(0.) as usize;
    let parents = folder.ancestors(room);
    let mut strip = line().h_full().items_stretch();
    let mut towards = parents.iter().skip(1).chain(Some(&folder.path));
    for (n, parent) in parents.iter().enumerate() {
        let on_path = towards.next().map(Location::leaf);
        strip = strip.child(branch(folder, key, n, parent.clone(), on_path, look, cx));
    }
    let own = uniform_list(
        ("column", key),
        folder.rows(),
        cx.processor(move |host, range: Range<usize>, _, cx| own_rows(host, key, range, cx)),
    )
    .track_scroll(&state.list)
    .size_full()
    .pt(px(4.));
    strip = strip.child(pane(p.line).child(own));
    strip = match folder.peek() {
        Some(inside) => strip.child(branch(folder, key, parents.len(), inside, None, look, cx)),
        None => match about(folder, look) {
            Some(about) => strip.child(about),
            None => strip,
        },
    };
    strip
}

/// One column's box, with the hairline that parts it from the next.
fn pane(line_color: Rgba) -> Div {
    col()
        .w(px(COLUMN))
        .h_full()
        .flex_none()
        .border_r_1()
        .border_color(line_color)
}

/// A row as a column draws it: the object, the name, and a chevron on what can be opened.
fn compact(entry: &Entry, look: &Look, fill: Option<Rgba>) -> Div {
    let p = look.palette;
    line()
        .w_full()
        .h_full()
        .pl(px(4.))
        .pr(px(4.))
        .gap(px(8.))
        .rounded(px(6.))
        .when_some(fill, |r, fill| r.bg(fill))
        .when(fill.is_none(), |r| r.hover(move |style| style.bg(p.hover)))
        .child(object(row::icon(entry, look.local)).when(entry.hidden, |i| i.opacity(0.5)))
        .child(label(entry.name.clone()).flex_1())
        .when(entry.kind == Kind::Folder, |r| {
            r.child(glyph(Icon::ChevronRight, p.ink_4).size(px(22.)).mx(px(-3.)))
        })
}

fn slot(inner: impl IntoElement) -> AnyElement {
    div()
        .w_full()
        .h(px(metric::ROW))
        .px(px(metric::INSET))
        .child(inner)
        .into_any_element()
}

fn own_rows<H: Host>(host: &H, key: Key, range: Range<usize>, cx: &Context<H>) -> Vec<AnyElement> {
    let Some(folder) = host.folder(key) else {
        return Vec::new();
    };
    let look = host.look(key);
    let p = look.palette;
    let chosen = folder.selected.len();
    range
        .filter(|&index| index < folder.rows())
        .map(|index| {
            let entry = folder.at(index);
            let selected = folder.selected.contains(&index);
            let fill = selected.then_some(if look.active {
                p.selected
            } else {
                p.selected_idle
            });
            let dragging: SharedString = if selected && chosen > 1 {
                format!("{chosen} items").into()
            } else {
                entry.name.clone().into()
            };
            slot(row::interact(
                compact(entry, &look, fill).id(("own", index)),
                key,
                index,
                selected,
                folder.generation,
                dragging,
                entry.kind == Kind::Folder,
                &look,
                cx,
            ))
        })
        .collect()
}

/// A column listing some other folder. Its rows only take you places.
fn branch<H: Host>(
    folder: &Folder,
    key: Key,
    n: usize,
    at: Location,
    on_path: Option<String>,
    look: &Look,
    cx: &Context<H>,
) -> Div {
    let p = look.palette;
    let rows = at.clone();
    let list = uniform_list(
        ("branch", key * 16 + n as u64),
        match folder.branch(&at) {
            Some(Branch::Ready(entries)) => entries
                .iter()
                .filter(|e| folder.show_hidden || !e.hidden)
                .count(),
            Some(Branch::Failed(_)) => 1,
            _ => 0,
        },
        cx.processor(move |host, range: Range<usize>, _, cx| {
            branch_rows(host, key, &rows, on_path.as_deref(), range, cx)
        }),
    )
    .size_full()
    .pt(px(4.));
    pane(p.line).child(list)
}

fn branch_rows<H: Host>(
    host: &H,
    key: Key,
    at: &Location,
    on_path: Option<&str>,
    range: Range<usize>,
    cx: &Context<H>,
) -> Vec<AnyElement> {
    let Some(folder) = host.folder(key) else {
        return Vec::new();
    };
    let look = host.look(key);
    let p = look.palette;
    let entries = match folder.branch(at) {
        Some(Branch::Ready(entries)) => entries,
        Some(Branch::Failed(why)) if range.start == 0 => {
            return vec![slot(detail(why.clone(), p.ink_3).px(px(6.)))];
        }
        _ => return Vec::new(),
    };
    let order = folder.ordered(entries);
    range
        .filter(|&index| index < order.len())
        .map(|index| {
            let entry = &entries[order[index]];
            let here = on_path == Some(entry.name.as_str());
            let (to, reveal) = if entry.kind == Kind::Folder {
                (at.child(&entry.name), None)
            } else {
                (at.clone(), Some(entry.name.clone()))
            };
            slot(
                compact(entry, &look, here.then_some(p.selected_idle))
                    .id(("leads", index))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |host, _, w, cx| {
                            cx.stop_propagation();
                            host.act(key, Intent::Focus, w, cx);
                            host.act(
                                key,
                                Intent::Go {
                                    to: to.clone(),
                                    reveal: reveal.clone(),
                                },
                                w,
                                cx,
                            );
                            cx.notify()
                        }),
                    ),
            )
        })
        .collect()
}

/// What the one selected file is.
fn about(folder: &Folder, look: &Look) -> Option<Div> {
    if folder.selected.len() != 1 {
        return None;
    }
    let p = look.palette;
    let entry = folder.selection().next()?;
    let mut facts = vec![entry.kind_label()];
    if entry.kind == Kind::File {
        facts.push(format::bytes(entry.size));
    }
    let mut about = col()
        .w(px(ABOUT))
        .flex_none()
        .items_center()
        .pt(px(34.))
        .px(px(12.))
        .gap(px(2.))
        .child(
            object(row::icon(entry, look.local))
                .size(px(46.))
                .mb(px(8.)),
        )
        .child(label(entry.name.clone()).max_w_full().font_weight(STRONG))
        .child(detail(facts.join(", "), p.ink_3));
    if entry.modified.is_some() {
        about = about.child(detail(
            format!("Modified {}", format::date(entry.modified)),
            p.ink_3,
        ));
    }
    if let Some(leads) = &entry.target {
        about = about.child(detail(format!("Leads to {leads}"), p.ink_3));
    }
    Some(about)
}
