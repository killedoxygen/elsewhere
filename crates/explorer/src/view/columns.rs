//! A folder as columns: its parents to the left, and to the right the inside of whatever
//! is selected, or what the selected file is.
use super::{
    Destination, Ghost, Host, Intent, Key, Look, Mark, Target, drag,
    lines::{Line, Lines},
    row,
};
use crate::{
    Entry, Kind, Location,
    folder::{Branch, Folder},
};
use gpui::{prelude::*, *};
use kit::{Icon, STRONG, col, detail, format, glyph, label, line, object, row as flex};
use std::ops::Range;

const COLUMN: f32 = 190.;
/// The column that says what a file is.
const ABOUT: f32 = 210.;

pub(super) fn parents(folder: &Folder, width: f32) -> Vec<Location> {
    let room = ((width - COLUMN - ABOUT) / COLUMN).floor().max(0.) as usize;
    folder.ancestors(room)
}

pub(super) fn branch_count(folder: &Folder, at: &Location) -> usize {
    match folder.branch(at) {
        Some(Branch::Ready(_)) => folder.branch_order(at).map_or(0, |order| order.len()),
        Some(Branch::Failed(_)) => 1,
        _ => 0,
    }
}

pub(super) fn draw<H: Host>(
    host: &mut H,
    key: Key,
    look: &Look,
    ghosts: Vec<Ghost>,
    cx: &Context<H>,
) -> impl IntoElement + use<H> {
    let p = look.palette;
    let folder = host.folder(key).expect("drawn folders exist");
    let state = host.state(key);
    // The folder itself and what it leads to always show; parents take what is left.
    let parents = parents(folder, look.width);
    let mut strip = flex().size_full().items_stretch();
    let mut towards = parents.iter().skip(1).chain(Some(&folder.path));
    for (n, parent) in parents.iter().enumerate() {
        let on_path = towards.next().map(Location::leaf);
        strip = strip.child(branch(folder, key, n, parent.clone(), on_path, look, cx));
    }
    let own = uniform_list(
        ("column", key),
        folder.rows() + ghosts.len(),
        cx.processor(move |host, range: Range<usize>, _, cx| own_rows(host, key, range, cx)),
    )
    .track_scroll(&state.list)
    .size_full()
    .pt(px(4.));
    strip = strip.child(pane(p.line).child(own));
    match folder.peek() {
        Some(inside) => strip.child(branch(folder, key, parents.len(), inside, None, look, cx)),
        None => strip.children(about(folder, look)),
    }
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

/// The chevron on what can be stepped into.
fn opens(look: &Look) -> impl IntoElement {
    glyph(Icon::ChevronRight, look.palette.ink_4)
        .size(px(22.))
        .mx(px(-3.))
}

/// A row as a column draws it: the same line as a list's, with no room for columns of
/// its own. What a transfer is doing is said at its end.
fn compact(entry: &Entry, mark: &Mark, selected: bool, look: &Look) -> kit::Line {
    let p = look.palette;
    let line = row::face(entry, mark, selected, look).note(None);
    let said = mark.amount.clone().or_else(|| mark.when.clone());
    match said {
        Some(said) => {
            line.trail(detail(said, if mark.moving { p.accent } else { p.ink_3 }).flex_none())
        }
        None if entry.kind == Kind::Folder => line.trail(opens(look)),
        None => line,
    }
}

fn own_rows<H: Host>(host: &H, key: Key, range: Range<usize>, cx: &Context<H>) -> Vec<AnyElement> {
    let Some(folder) = host.folder(key) else {
        return Vec::new();
    };
    let look = host.look(key);
    let mut ghosts = host.ghosts(key);
    let placed = Lines::new(folder, &mut ghosts);
    let rows = folder.rows();
    range
        .filter(|&at| at < placed.count(rows))
        .map(|at| {
            let shape = match placed.resolve(at) {
                Line::Ghost(index, _) => {
                    let ghost = &ghosts[index];
                    row::react(
                        compact(&ghost.entry, &ghost.mark, false, &look).into_div(),
                        &ghost.entry,
                        key,
                        Target::Ghost(ghost.id),
                        false,
                        folder.generation,
                        &look,
                        cx,
                    )
                }
                Line::Row(index) => {
                    let entry = folder.at(index);
                    let selected = folder.selected.contains(&index);
                    row::react(
                        compact(entry, &host.mark(key, index, entry), selected, &look).into_div(),
                        entry,
                        key,
                        Target::Row(index),
                        selected,
                        folder.generation,
                        &look,
                        cx,
                    )
                }
            };
            kit::slot(shape).into_any_element()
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
    let count = branch_count(folder, &at);
    let rows = at.clone();
    let list = uniform_list(
        ("branch", key * 16 + n as u64),
        count,
        cx.processor(move |host, range: Range<usize>, _, cx| {
            branch_rows(host, key, &rows, on_path.as_deref(), range, cx)
        }),
    )
    .size_full()
    .pt(px(4.));
    let area = pane(p.line).child(list);
    area.when(!look.stale, |area| {
        drag::receive(
            area,
            key,
            Destination::Column(at),
            move |s| s.bg(p.selected_idle),
            cx,
        )
    })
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
            return vec![kit::slot(detail(why.clone(), p.ink_3).px(px(6.))).into_any_element()];
        }
        _ => return Vec::new(),
    };
    let Some(order) = folder.branch_order(at) else {
        return Vec::new();
    };
    range
        .filter_map(|index| Some((index, &entries[*order.get(index)?])))
        .map(|(index, entry)| {
            let here = on_path == Some(entry.name.as_str());
            let (to, reveal) = if entry.kind == Kind::Folder {
                (at.child(&entry.name), None)
            } else {
                (at.clone(), Some(entry.name.clone()))
            };
            let mut shape = line(p)
                .object(super::object_for(&entry.name, entry.kind, look.local))
                .name(entry.name.clone())
                .quiet(entry.hidden)
                .marked(here);
            if entry.kind == Kind::Folder {
                shape = shape.trail(opens(&look));
            }
            // Navigate on release. A drag must leave the visible column in place.
            let place = at.child(&entry.name);
            let line = shape
                .into_div()
                .id(("leads", index))
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |host, _, w, cx| {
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
                }));
            let line = drag::draggable(
                line,
                key,
                drag::Pickup::Single(place.clone(), entry.kind),
                &look,
                cx,
            );
            let line = line.when(entry.kind == Kind::Folder && !look.stale, |line| {
                drag::receive(
                    line,
                    key,
                    Destination::Column(place),
                    drag::subfolder(p),
                    cx,
                )
            });
            kit::slot(line).into_any_element()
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
            object(super::object_for(&entry.name, entry.kind, look.local))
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
