//! Column captions and rows. One rule, under the captions.
use super::{menus, transfers};
use crate::{
    files::Kind,
    pane::{Column, Side},
    ui::{
        actions::{Action, Cx},
        format,
        icons::{self, Icon},
        model::jobs,
        theme::{Palette, face, metric},
        widgets::{rect, row, surface, text},
    },
};
use eframe::egui::*;

/// Horizontal edges of the columns, shared by the captions and every row.
struct Columns {
    icon: f32,
    name: f32,
    name_end: f32,
    size_right: f32,
    modified: Option<f32>,
}

impl Columns {
    fn of(area: Rect) -> Self {
        let end = area.right() - 14.;
        let modified = (area.width() >= metric::MODIFIED_FROM).then_some(end - 96.);
        let size_right = modified.map_or(end, |x| x - 8.);
        let left = area.left() + metric::INSET + 4.;
        Self {
            icon: left + icons::CELL / 2.,
            name: left + icons::CELL + 8.,
            name_end: size_right - 72.,
            size_right,
            modified,
        }
    }
}

pub fn show(ui: &mut Ui, area: Rect, side: Side, cx: &mut Cx) {
    let p = Palette::get(ui);
    let app = cx.app;
    let pane = app.pane(side);
    let active = app.active == side;
    let columns = Columns::of(area);
    let head = area.with_max_y(area.top() + metric::CAPTIONS);
    captions(ui, head, &columns, side, cx);
    surface::rule_below(ui, head);

    let total = pane.visible.len();
    let mut body = Rect::from_min_max(head.left_bottom() + vec2(0., 4.), area.max);
    let landing = jobs::running(&app.jobs).filter(|job| jobs::lands_in(job, &pane.path));
    if let Some(job) = landing {
        let first = rect(
            body.left() + metric::INSET,
            body.top(),
            body.width() - 2. * metric::INSET,
            metric::ROW,
        );
        transfers::landing_row(ui, first, job, columns.size_right, columns.modified, cx);
        body.min.y += metric::ROW;
    }
    if total == 0 && landing.is_none() {
        let words = if pane.loading {
            "Loading…"
        } else if pane.search.is_empty() {
            "This folder is empty"
        } else {
            "No matching files"
        };
        text::label(
            ui,
            body.center(),
            Align2::CENTER_CENTER,
            words,
            face::body(),
            p.ink_3,
        );
    }

    let mut list = surface::region(ui, body, "list");
    list.spacing_mut().item_spacing.y = 0.;
    let ground = list.interact(body, list.scope_id().with("ground"), Sense::click());
    if ground.clicked() || ground.secondary_clicked() {
        cx.emit(Action::Deselect(side));
        cx.emit(Action::Focus(side));
    }
    ground.context_menu(|ui| menus::folder(ui, side, cx));

    let mut scroll = ScrollArea::vertical()
        .id_salt("files")
        .auto_shrink([false, false]);
    if let Some(target) = pane.scroll_to {
        scroll = scroll
            .vertical_scroll_offset((target as f32 * metric::ROW - body.height() / 2.).max(0.));
        cx.emit(Action::Scrolled(side, target));
    }
    scroll.show_rows(&mut list, metric::ROW, total, |ui, range| {
        for index in range {
            let (area, response) = ui.allocate_exact_size(
                vec2(ui.available_width(), metric::ROW),
                Sense::click_and_drag(),
            );
            if !ui.is_rect_visible(area) {
                continue;
            }
            let selected = pane.selected.contains(&index);
            let block = area.shrink2(vec2(metric::INSET, 0.));
            if selected {
                row::fill(
                    ui,
                    block,
                    row::Fill::Selected {
                        active,
                        joins_above: index > 0 && pane.selected.contains(&(index - 1)),
                        joins_below: pane.selected.contains(&(index + 1)),
                    },
                    false,
                );
            } else if response.hovered() || response.context_menu_opened() {
                row::fill(ui, block, row::Fill::Hover, false);
            }
            let entry = pane.at(index);
            let y = area.center().y;
            icons::paint_object(
                ui,
                pos2(columns.icon, y),
                Icon::for_entry(&entry.name, entry.kind),
                if entry.hidden { 0.55 } else { 1. },
            );
            let name = Rect::from_min_max(
                pos2(columns.name, area.top()),
                pos2(columns.name_end, area.bottom()),
            );
            text::clipped(
                ui,
                name,
                &entry.name,
                face::body(),
                if entry.hidden { p.ink_2 } else { p.ink },
            );
            let detail = if selected { p.ink_2 } else { p.ink_3 };
            if entry.kind == Kind::File {
                text::label(
                    ui,
                    pos2(columns.size_right, y),
                    Align2::RIGHT_CENTER,
                    &format::bytes(entry.size),
                    face::detail(),
                    detail,
                );
            }
            if let Some(x) = columns.modified {
                text::label(
                    ui,
                    pos2(x, y),
                    Align2::LEFT_CENTER,
                    &format::date(entry.modified),
                    face::detail(),
                    detail,
                );
            }
            let response = if text::measure(ui, &entry.name, face::body()) > name.width() {
                response.on_hover_text(entry.name.clone())
            } else {
                response
            };
            if response.clicked() || response.secondary_clicked() || response.drag_started() {
                if response.clicked() || !selected {
                    let keys = ui.input(|i| i.modifiers);
                    cx.emit(Action::Select {
                        side,
                        row: index,
                        extend: keys.shift,
                        toggle: keys.command && !response.drag_started(),
                        reveal: false,
                    });
                } else {
                    cx.emit(Action::Focus(side));
                }
            }
            if response.drag_started() && !cx.view.frame.compact {
                cx.view.drag = Some(side);
            }
            if response.double_clicked() {
                cx.emit(Action::Open(side, index));
            }
            response.context_menu(|ui| menus::row(ui, side, index, cx));
        }
    });
}

fn captions(ui: &Ui, head: Rect, columns: &Columns, side: Side, cx: &mut Cx) {
    let p = Palette::get(ui);
    let app = cx.app;
    let pane = app.pane(side);
    let y = head.center().y - 1.;
    for (column, title, from, to) in [
        (
            Column::Name,
            "Name",
            head.left() + 16.,
            head.left() + 16. + 56.,
        ),
        (
            Column::Size,
            "Size",
            columns.size_right - 56.,
            columns.size_right,
        ),
        (
            Column::Modified,
            "Modified",
            columns.modified.unwrap_or(f32::NAN),
            columns.modified.unwrap_or(f32::NAN) + 80.,
        ),
    ] {
        if from.is_nan() {
            continue;
        }
        let hit = Rect::from_min_max(
            pos2(from - 6., head.top() + 2.),
            pos2(to + 6., head.bottom()),
        );
        let response = ui
            .interact(hit, ui.make_persistent_id(title), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let sorted = pane.column == column;
        let ink = if response.hovered() {
            p.ink
        } else if sorted {
            p.ink_2
        } else {
            p.ink_3
        };
        // Numbers hang from the right edge, so their caption does too.
        let numeric = column == Column::Size;
        let caption = text::label(
            ui,
            pos2(if numeric { to } else { from }, y),
            if numeric {
                Align2::RIGHT_CENTER
            } else {
                Align2::LEFT_CENTER
            },
            title,
            face::caption(),
            ink,
        );
        if sorted {
            let at = if numeric {
                caption.left_center() - vec2(9., 0.)
            } else {
                caption.right_center() + vec2(9., 0.)
            };
            let icon = if pane.descending {
                Icon::SortDown
            } else {
                Icon::SortUp
            };
            icons::paint(ui, at, icon, ink);
        }
        if response.clicked() {
            cx.emit(Action::Sort(side, column));
        }
    }
    // What is here, or what is chosen, said once where the eye already is.
    let chosen = pane.selected.len();
    let tally = if chosen > 0 {
        let size = pane
            .selection()
            .try_fold(0u64, |sum, e| {
                (e.kind == Kind::File).then(|| sum.saturating_add(e.size))
            })
            .map(|n| format!(" · {}", format::bytes(n)))
            .unwrap_or_default();
        format!("{chosen} selected{size}")
    } else {
        format::count(pane.visible.len(), "item", "items")
    };
    let right = columns.name_end;
    if text::measure(ui, &tally, face::caption()) < right - head.left() - 96. {
        text::label(
            ui,
            pos2(right, y),
            Align2::RIGHT_CENTER,
            &tally,
            face::caption(),
            if chosen > 0 && app.active == side {
                p.accent
            } else {
                p.ink_3
            },
        );
    }
}
