//! One listed thing, drawn as a line. Every state it can be in keeps the one row height
//! and says what is true of the file in words beside its name.
use super::{Details, Dragged, Ghost, Host, Intent, Key, Look, Mark, Target, object_for};
use crate::{Entry, Kind};
use gpui::{prelude::*, *};
use kit::{Align, Line, answer, format, hint, line, opener, row};

/// Everything a row is drawn from.
pub(super) struct Shown<'a> {
    pub entry: &'a Entry,
    pub target: Target,
    pub depth: usize,
    /// The row is part of a tree: it keeps room for the chevron whether it has one or not.
    pub tree: bool,
    /// A folder that can open in place, and whether it is open.
    pub unfolded: Option<bool>,
    pub selected: bool,
    /// The rows above and below are selected too, so the fills run together.
    pub above: bool,
    pub below: bool,
    pub mark: Mark,
    /// The listing this row belongs to, and what a drag of it is called.
    pub generation: u64,
    pub dragging: SharedString,
}

/// What a drag of this row is called while it follows the pointer.
pub(super) fn dragging(entry: &Entry, selected: bool, chosen: usize) -> SharedString {
    if selected && chosen > 1 {
        format!("{chosen} items").into()
    } else {
        entry.name.clone().into()
    }
}

/// The part every layout shares: the object, the name or the field it is typed in, the
/// note, and what the line is drawn on.
pub(super) fn face(entry: &Entry, mark: &Mark, selected: bool, look: &Look) -> Line {
    let note = mark
        .note
        .clone()
        .or_else(|| entry.target.as_ref().map(|to| format!("to {to}").into()));
    line(look.palette)
        .object(object_for(&entry.name, entry.kind, look.local))
        .name(entry.name.clone())
        .field(mark.field.clone())
        .note(note)
        .alarm(mark.alarm)
        .quiet(entry.hidden)
        .faint(mark.dim || look.stale)
        .selected(selected, look.active)
        .held(!mark.answers.is_empty() || mark.fill.is_some())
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

/// The buttons a row is asking with. The last is the one to press.
pub(super) fn answers<H: Host>(
    mut line: Line,
    mark: &Mark,
    key: Key,
    target: Target,
    look: &Look,
    cx: &Context<H>,
) -> Line {
    let p = look.palette;
    let last = mark.answers.len().saturating_sub(1);
    for (choice, title) in mark.answers.iter().enumerate() {
        line = line.trail(
            answer(title.clone(), choice == last, choice == 0 && last > 0, p)
                .id(("answer", choice))
                .role(Role::Button)
                .aria_label(title.clone())
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |host, _, w, cx| {
                    cx.stop_propagation();
                    host.act(key, Intent::Answer { target, choice }, w, cx);
                    cx.notify()
                })),
        );
    }
    line
}

/// The columns after the name, each in its fixed width so headings line up with them.
/// A transfer speaks through the same columns: how far along where the size would be,
/// what it is doing where the date would be.
fn cells(mut line: Line, entry: &Entry, mark: &Mark, details: Details, look: &Look) -> Line {
    let p = look.palette;
    let live = if mark.moving { p.accent } else { p.ink_3 };
    if details.kind {
        line = line.cell(
            entry.kind_label(),
            details.widths.get(super::Edge::Kind),
            Align::Start,
        );
    }
    // Without a date column, what it is doing is said where the size would be.
    let amount = mark
        .amount
        .clone()
        .or_else(|| mark.when.clone().filter(|_| !details.modified));
    if details.size {
        line = match amount {
            Some(amount) => line.cell_in(
                amount,
                details.widths.get(super::Edge::Size),
                Align::End,
                live,
            ),
            None if entry.kind == Kind::File => line.cell(
                format::bytes(entry.size),
                details.widths.get(super::Edge::Size),
                Align::End,
            ),
            None => line.cell("", details.widths.get(super::Edge::Size), Align::End),
        };
    }
    if details.modified {
        line = match &mark.when {
            Some(when) => {
                let ink = if mark.moving {
                    p.accent
                } else if mark.dim {
                    p.ink_3
                } else {
                    p.ink
                };
                line.cell_in(
                    when.clone(),
                    details.widths.get(super::Edge::Modified),
                    Align::Start,
                    ink,
                )
            }
            None => line.cell(
                format::date(entry.modified),
                details.widths.get(super::Edge::Modified),
                Align::Start,
            ),
        };
    }
    if details.permissions {
        line = line.cell(
            entry.permission_text().unwrap_or_default(),
            details.widths.get(super::Edge::Permissions),
            Align::Start,
        );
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
    shown: Shown<'_>,
    key: Key,
    look: &Look,
    details: Details,
    cx: &Context<H>,
) -> AnyElement {
    let Shown {
        entry,
        target,
        depth,
        tree,
        unfolded,
        selected,
        above,
        below,
        mark,
        generation,
        dragging,
    } = shown;
    let mut line = face(entry, &mark, selected, look)
        .indent(depth)
        .joined(above, below);
    if tree {
        // Every row of a tree keeps the chevron's room, so names line up down the list.
        line = match (unfolded, target) {
            (Some(open), Target::Row(row)) => line.lead(chevron(key, row, open, look, cx)),
            _ => line.lead_kept(),
        };
    }
    line = if mark.answers.is_empty() {
        cells(line, entry, &mark, details, look)
    } else {
        answers(line, &mark, key, target, look, cx)
    };
    let shape = react(
        line.into_div(),
        entry,
        key,
        target,
        selected,
        generation,
        dragging,
        look,
        cx,
    )
    // A name too long to show whole can still be read whole.
    .when(entry.name.chars().count() > 24, |shape| {
        shape.tooltip(hint(entry.name.clone(), look.palette))
    });
    kit::slot(shape).into_any_element()
}

/// A row for something that is waiting for an answer, for layouts whose own shape has
/// no room for buttons. It is drawn above them, as a row of a list would be.
pub(super) fn asking<H: Host>(ghost: &Ghost, key: Key, look: &Look, cx: &Context<H>) -> AnyElement {
    let target = Target::Ghost(ghost.id);
    let line = face(&ghost.entry, &ghost.mark, false, look);
    let line = if ghost.mark.answers.is_empty() {
        cells(
            line,
            &ghost.entry,
            &ghost.mark,
            look.details.fitting(look.width),
            look,
        )
    } else {
        answers(line, &ghost.mark, key, target, look, cx)
    };
    let id = ghost.id;
    let destination = ghost.under.as_ref().map_or_else(
        || ghost.entry.name.clone(),
        |folder| folder.child(&ghost.entry.name).label(),
    );
    kit::slot(
        line.into_div()
            .id(("asking", id))
            .role(Role::ListItem)
            .aria_label(destination.clone())
            .tooltip(hint(destination, look.palette))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |host, _, w, cx| {
                cx.stop_propagation();
                host.act(key, Intent::Ghost(id), w, cx);
                cx.notify()
            })),
    )
    .into_any_element()
}

/// Make a drawn thing answer as what it stands for: a listed row, or something that is
/// not listed yet.
#[allow(clippy::too_many_arguments)]
pub(super) fn react<H: Host>(
    shape: Div,
    entry: &Entry,
    key: Key,
    target: Target,
    selected: bool,
    generation: u64,
    dragging: SharedString,
    look: &Look,
    cx: &Context<H>,
) -> Stateful<Div> {
    match target {
        Target::Ghost(id) => shape
            .id(("ghost", id))
            .role(Role::ListItem)
            .aria_label(entry.name.clone())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |host, _, w, cx| {
                cx.stop_propagation();
                host.act(key, Intent::Ghost(id), w, cx);
                cx.notify()
            })),
        Target::Row(row) => interact(
            shape
                .id(("row", row))
                .role(Role::ListBoxOption)
                .aria_label(entry.name.clone())
                .aria_selected(selected),
            key,
            row,
            selected,
            generation,
            dragging,
            entry.kind == Kind::Folder,
            look,
            cx,
        ),
    }
}

/// What every listed thing answers to, whatever shape it is drawn in: a press selects, a
/// second opens, the other button asks for the menu, and it can be picked up.
#[allow(clippy::too_many_arguments)]
fn interact<H: Host>(
    line: Stateful<Div>,
    key: Key,
    row: usize,
    selected: bool,
    generation: u64,
    dragging: SharedString,
    folder: bool,
    look: &Look,
    cx: &Context<H>,
) -> Stateful<Div> {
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
                if event.click_count == 2 {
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
        }))
        .on_drag(
            Dragged {
                from: key,
                generation,
                label: dragging,
                palette: look.palette,
            },
            |dragged, _, _, cx| cx.new(|_| dragged.clone()),
        );
    if folder {
        receive(line, key, row, look, cx)
    } else {
        line
    }
}

/// A folder takes what is dropped on it.
fn receive<H: Host>(
    line: Stateful<Div>,
    key: Key,
    row: usize,
    look: &Look,
    cx: &Context<H>,
) -> Stateful<Div> {
    let p = look.palette;
    let hint = div()
        .rounded(px(5.))
        .px(px(6.))
        .bg(p.ink)
        .text_color(p.surface)
        .text_size(px(12.))
        .line_height(px(20.))
        .child("Copy here");
    let mask = kit::row()
        .absolute()
        .inset_0()
        .justify_end()
        .items_start()
        .pt(px(4.))
        .pr(px(6.))
        .opacity(0.)
        .drag_over::<Dragged>(|s, _, _, _| s.opacity(1.))
        .drag_over::<ExternalPaths>(|s, _, _, _| s.opacity(1.))
        .child(
            kit::row()
                .w(px(look.details.widths.get(super::Edge::Modified) + 6.))
                .max_w_full()
                .bg(p.surface.blend(p.selected))
                .justify_end()
                .child(hint),
        );
    line.relative()
        .child(mask)
        .drag_over::<Dragged>(move |style, _, _, _| style.bg(p.selected))
        .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(p.selected))
        .on_drop(cx.listener(move |host, dragged: &Dragged, w, cx| {
            cx.stop_propagation();
            host.act(
                key,
                Intent::Drop {
                    from: dragged.from,
                    generation: dragged.generation,
                    onto: Some(row),
                },
                w,
                cx,
            );
            cx.notify()
        }))
        .on_drop(cx.listener(move |host, paths: &ExternalPaths, w, cx| {
            cx.stop_propagation();
            host.act(
                key,
                Intent::DropPaths {
                    paths: paths.paths().to_vec(),
                    onto: Some(row),
                },
                w,
                cx,
            );
            cx.notify()
        }))
}
