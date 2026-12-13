//! One row of a list or a tree. Every state a row can be in keeps the one row height, and
//! says what is true of the file in words beside its name.
use super::{Details, Dragged, Host, Intent, Key, Look, Mark, Target, object_for};
use crate::{Entry, Kind};
use gpui::{prelude::*, *};
use kit::{
    Icon, STRONG, button, detail, format, glyph, hint, label, metric, object, primary,
    progress_fill, row,
};

/// One level of a tree is this far in from the one above.
const INDENT: f32 = 18.;
const CHEVRON: f32 = 16.;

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

/// The object for an entry, in the stock of the place it is in.
pub(super) fn icon(entry: &Entry, local: bool) -> Icon {
    if entry.kind == Kind::Folder && local {
        Icon::LocalFolder
    } else {
        object_for(&entry.name, entry.kind)
    }
}

pub(super) fn draw<H: Host>(
    shown: Shown<'_>,
    key: Key,
    look: &Look,
    details: Details,
    cx: &Context<H>,
) -> AnyElement {
    let p = look.palette;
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
    let faint = mark.dim || look.stale;
    let mut line = row()
        .relative()
        .w_full()
        .h_full()
        .pl(px(4.))
        .pr(px(8.))
        .gap(px(8.))
        .rounded(px(6.));
    if selected {
        line = line
            .bg(if look.active {
                p.selected
            } else {
                p.selected_idle
            })
            .when(above, |r| r.rounded_t_none())
            .when(below, |r| r.rounded_b_none());
    } else if mark.flash > 0. {
        let lit = Rgba {
            a: mark.flash.clamp(0., 1.),
            ..p.selected
        };
        line = line.bg(p.surface.blend(lit));
    } else if !mark.answers.is_empty() || mark.fill.is_some() {
        line = line.bg(p.selected_idle);
    } else {
        line = line.hover(move |style| style.bg(p.hover));
    }
    if let Some((id, share)) = mark.fill {
        line = line.child(progress_fill(id, share, p.selected, look.reduce_motion));
    }
    if depth > 0 {
        line = line.child(div().w(px(depth as f32 * INDENT)).flex_none());
    }
    if tree {
        // Every row of a tree keeps the chevron's room, so names line up down the list.
        let gutter = row()
            .w(px(CHEVRON))
            .h_full()
            .flex_none()
            .justify_center()
            .mr(px(-4.));
        line = match (unfolded, target) {
            (Some(open), Target::Row(row)) => {
                let chevron = if open {
                    Icon::SortDown
                } else {
                    Icon::ChevronRight
                };
                line.child(
                    gutter
                        .child(glyph(chevron, p.ink_3).size(px(22.)))
                        .id(("unfold", row))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |host, _, w, cx| {
                                cx.stop_propagation();
                                host.act(key, Intent::Focus, w, cx);
                                host.act(key, Intent::Unfold { row, open: !open }, w, cx);
                                cx.notify()
                            }),
                        ),
                )
            }
            _ => line.child(gutter),
        };
    }
    let quiet = entry.hidden || faint;
    line = line.child(object(icon(entry, look.local)).when(quiet, |i| i.opacity(0.5)));
    let mut name = row().flex_1().gap(px(6.)).overflow_hidden();
    name = match &mark.field {
        Some(field) => name.child(
            row()
                .flex_1()
                .h(px(22.))
                .px(px(5.))
                .rounded(px(5.))
                .border_1()
                .border_color(p.accent)
                .bg(p.surface)
                .child(field.clone()),
        ),
        None => name.child(
            label(entry.name.clone())
                .flex_shrink_0()
                .max_w_full()
                .when(quiet, |l| l.text_color(p.ink_3)),
        ),
    };
    if let Some(note) = &mark.note {
        name =
            name.child(label(note.clone()).text_color(if mark.alarm { p.accent } else { p.ink_3 }));
    } else if let Some(leads) = &entry.target {
        name = name.child(label(format!("to {leads}")).text_color(p.ink_3));
    }
    line = line.child(name);
    if !mark.answers.is_empty() {
        let last = mark.answers.len() - 1;
        let mut answers = row().flex_none().gap(px(4.));
        for (choice, title) in mark.answers.iter().enumerate() {
            let face = if choice == last {
                primary(title.clone(), p)
            } else if choice == 0 && last > 0 {
                button(title.clone(), p).text_color(p.ink_2)
            } else {
                button(title.clone(), p).font_weight(STRONG)
            };
            answers = answers.child(
                face.h(px(22.))
                    .px(px(8.))
                    .id(("answer", choice))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |host, _, w, cx| {
                        cx.stop_propagation();
                        host.act(key, Intent::Answer { target, choice }, w, cx);
                        cx.notify()
                    })),
            );
        }
        line = line.child(answers);
    } else if let Some(status) = &mark.status {
        line = line.child(
            detail(status.clone(), if mark.moving { p.accent } else { p.ink_3 })
                .flex_none()
                .text_right(),
        );
    } else {
        line = columns(line, entry, &mark, details, look);
    }
    let id = match target {
        Target::Row(row) => ElementId::from(("row", row)),
        Target::Ghost(id) => ElementId::from(("ghost", id)),
    };
    let mut line = line.id(id).when(entry.name.chars().count() > 24, |r| {
        r.tooltip(hint(entry.name.clone(), p))
    });
    match target {
        Target::Ghost(id) => {
            line = line
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |host, _, w, cx| {
                    cx.stop_propagation();
                    host.act(key, Intent::Ghost(id), w, cx);
                    cx.notify()
                }));
        }
        Target::Row(row) => {
            let folder = entry.kind == Kind::Folder;
            line = interact(
                line, key, row, selected, generation, dragging, folder, look, cx,
            );
        }
    }
    div()
        .w_full()
        .h(px(metric::ROW))
        .px(px(metric::INSET))
        .when(faint, |r| r.opacity(0.5))
        .child(line)
        .into_any_element()
}

/// What every listed thing answers to, whatever shape it is drawn in: a press selects, a
/// second opens, the other button asks for the menu, and it can be picked up.
#[allow(clippy::too_many_arguments)]
pub(super) fn interact<H: Host>(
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

/// A folder row takes what is dropped on it.
fn receive<H: Host>(
    line: Stateful<Div>,
    key: Key,
    row: usize,
    look: &Look,
    cx: &Context<H>,
) -> Stateful<Div> {
    let p = look.palette;
    line.drag_over::<Dragged>(move |style, _, _, _| style.bg(p.selected))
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

/// The columns after the name, each in its fixed width so headings line up with them.
fn columns(line: Div, entry: &Entry, mark: &Mark, details: Details, look: &Look) -> Div {
    let p = look.palette;
    let cell = |text: String, width: f32| detail(text, p.ink_3).w(px(width)).flex_none();
    line.when(details.kind, |r| {
        r.child(cell(entry.kind_label(), Details::KIND))
    })
    .when(details.size, |r| {
        let size = if entry.kind == Kind::File {
            format::bytes(entry.size)
        } else {
            String::new()
        };
        r.child(cell(size, Details::SIZE).text_right())
    })
    .when(details.modified, |r| {
        let when = match &mark.when {
            Some(when) => when.to_string(),
            None => format::date(entry.modified),
        };
        r.child(cell(when, Details::MODIFIED).when(mark.when.is_some(), |c| c.text_color(p.ink)))
    })
    .when(details.permissions, |r| {
        r.child(cell(
            entry.permission_text().unwrap_or_default(),
            Details::PERMISSIONS,
        ))
    })
}
