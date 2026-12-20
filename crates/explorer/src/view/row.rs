//! One listed thing, drawn as a line. Every state it can be in keeps the one row height
//! and says what is true of the file in words beside its name.
use super::{
    Destination, Details, Edge, Host, Intent, Key, Look, Mark, Target, drag,
    lines::{Lines, Shown},
    object_for,
};
use crate::{Entry, Kind, folder::Mode};
use gpui::{prelude::*, *};
use kit::{Align, Hint, Line, format, line, opener, row};

/// The part every layout shares: the object, the name or the field it is typed in, the
/// note, and what the line is drawn on.
pub(super) fn face(entry: &Entry, mark: &Mark, selected: bool, look: &Look) -> Line {
    let note = mark
        .note
        .clone()
        .or_else(|| entry.target.as_ref().map(|to| format!("to {to}").into()));
    let icon = object_for(&entry.name, entry.kind, look.local);
    let line = line(look.palette);
    let line = match &mark.application {
        Some(app) => line.icon(
            div()
                .relative()
                .size(px(24.))
                .child(kit::object(icon))
                .child(app.badge(12., look, selected)),
        ),
        None => line.object(icon),
    };
    line.filename(entry.name.clone())
        .field(mark.field.clone())
        .note(note)
        .alarm(mark.alarm)
        .quiet(entry.hidden)
        .faint(mark.dim || look.stale)
        .selected(selected, look.active)
        .held(mark.fill.is_some())
        .lit(mark.flash)
        .fill(mark.fill, look.reduce_motion)
}

/// An entry as a line of a list, with the columns its folder shows at this width. Lists
/// outside a folder that show the same things, such as a comparison of two, draw them
/// through this so both are set in the same slots under the same headings.
pub fn listed(entry: &Entry, mark: &Mark, selected: bool, look: &Look) -> Line {
    cells(
        face(entry, mark, selected, look),
        entry,
        mark,
        look.details.fitting(look.width),
        look,
    )
}

/// The columns after the name, each in its fixed width so headings line up with them.
/// A transfer speaks through the same columns: how far along where the size would be,
/// what it is doing where the date would be.
fn cells(mut line: Line, entry: &Entry, mark: &Mark, details: Details, look: &Look) -> Line {
    let p = look.palette;
    for edge in details.edges() {
        let width = details.widths.get(edge);
        line = match edge {
            Edge::Kind => line.cell(entry.kind_label(), width, Align::Start),
            Edge::Size => {
                // Without a date column, show the transfer status in Size.
                let amount = mark
                    .amount
                    .as_ref()
                    .or(mark.when.as_ref().filter(|_| !details.modified));
                if let Some(amount) = amount {
                    let ink = if mark.moving { p.accent } else { p.ink_3 };
                    line.cell_in(amount.clone(), width, Align::End, ink)
                } else if entry.kind == Kind::File {
                    line.cell(format::bytes(entry.size), width, Align::End)
                } else {
                    line.cell("", width, Align::End)
                }
            }
            Edge::Modified => match &mark.when {
                Some(when) => {
                    let ink = if mark.moving {
                        p.accent
                    } else if mark.dim {
                        p.ink_3
                    } else {
                        p.ink
                    };
                    line.cell_in(when.clone(), width, Align::Start, ink)
                }
                None => line.cell(format::date(entry.modified), width, Align::Start),
            },
            Edge::Permissions => line.cell(
                entry.permission_text().unwrap_or_default(),
                width,
                Align::Start,
            ),
        };
    }
    line
}

/// The chevron that opens a folder in place, for the slot before the icon.
fn chevron<H: Host>(
    key: Key,
    row_index: usize,
    open: bool,
    look: &Look,
    cx: &Context<H>,
) -> Stateful<Div> {
    row()
        .size_full()
        .justify_center()
        .child(opener(open, look.palette.ink_3))
        .id(("unfold", row_index))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |host, _, w, cx| {
                cx.stop_propagation();
                host.act(key, Intent::Focus, w, cx);
                host.act(
                    key,
                    Intent::Unfold {
                        row: row_index,
                        open: !open,
                    },
                    w,
                    cx,
                );
                cx.notify()
            }),
        )
}

/// A row of a list or a tree.
pub(super) fn draw<H: Host>(
    item: &Shown<'_>,
    lines: &Lines,
    at: usize,
    key: Key,
    look: &Look,
    details: Details,
    cx: &Context<H>,
) -> Div {
    let mut line = face(item.entry, &item.mark, item.selected, look).indent(item.depth);
    if item.selected {
        line = line.joined(at > 0 && lines.selected(at - 1), lines.selected(at + 1));
    }
    if lines.folder.mode() == Mode::Tree {
        // Keep the chevron's room even on files and pending entries.
        line = if let Target::Row(row) = item.target
            && let Some(open) = lines.folder.unfolded(row)
        {
            line.lead(chevron(key, row, open, look, cx))
        } else {
            line.lead_kept()
        };
    }
    cells(line, item.entry, &item.mark, details, look).into_div()
}

/// Wire every layout to the same click, selection and drag behavior.
pub(super) fn react<H: Host>(
    shape: Div,
    item: &Shown<'_>,
    key: Key,
    folder: &crate::Folder,
    look: &Look,
    cx: &Context<H>,
) -> Stateful<Div> {
    let generation = folder.generation;
    let name = item.entry.name.clone();
    let row = match item.target {
        Target::Ghost(id) => {
            return shape
                .id(("ghost", id))
                .role(Role::ListItem)
                .aria_label(name)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |host, _, w, cx| {
                    cx.stop_propagation();
                    host.act(key, Intent::Ghost(id), w, cx);
                    cx.notify()
                }));
        }
        Target::Row(row) => row,
    };
    let selected = item.selected;
    let line = shape
        .id(("row", row))
        .role(Role::ListBoxOption)
        .aria_label(name)
        .aria_selected(selected)
        .when_some(item.mark.application.as_ref(), |r, app| {
            let description = format!("{} · Opens with {}", item.entry.kind_label(), app.name);
            r.aria_description(description.clone())
                .when(look.name_hints, |r| {
                    r.hint(format!("{}\n{description}", item.entry.name), look.palette)
                })
        })
        .when(look.focused_row == Some(row), |r| {
            r.aria_active_descendant()
        });
    let select = move |extend: bool, toggle: bool| Intent::Select {
        row,
        extend,
        toggle,
        reveal: false,
    };
    let line = line
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |host, event: &MouseDownEvent, w, cx| {
                cx.stop_propagation();
                host.act(key, Intent::Focus, w, cx);
                let (extend, toggle) = (event.modifiers.shift, event.modifiers.secondary(cx));
                if event.click_count == 2
                    && !extend
                    && !toggle
                    && host
                        .folder(key)
                        .is_some_and(|f| f.generation == generation && f.focus == Some(row))
                {
                    host.act(key, Intent::Open(row), w, cx);
                } else if !selected || extend || toggle {
                    host.act(key, select(extend, toggle), w, cx);
                }
                cx.notify()
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |host, e: &MouseDownEvent, w, cx| {
                cx.stop_propagation();
                host.act(key, Intent::Focus, w, cx);
                if !selected {
                    host.act(key, select(false, false), w, cx);
                }
                host.act(
                    key,
                    Intent::Menu {
                        row: Some(row),
                        at: e.position,
                    },
                    w,
                    cx,
                );
                cx.notify()
            }),
        )
        // Letting go of a plain click on one of several chosen rows keeps only it.
        // Doing that on the way down would make them impossible to drag together.
        .on_click(cx.listener(move |host, e: &ClickEvent, w, cx| {
            cx.stop_propagation();
            let m = e.modifiers();
            let current = host
                .folder(key)
                .is_some_and(|folder| folder.generation == generation);
            if e.click_count() == 1 && !m.shift && !m.secondary(cx) && current {
                host.act(key, select(false, false), w, cx);
                cx.notify()
            }
        }));
    let line = drag::draggable(line, key, drag::Pickup::Selection(row), look, cx);
    if item.entry.kind == Kind::Folder && !look.stale {
        drag::receive(
            line,
            key,
            Destination::Path(folder.location(row)),
            drag::subfolder(look.palette),
            cx,
        )
    } else {
        line
    }
}
