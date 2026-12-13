//! One pane: a single toolbar, then its file list.
use super::{file_list, menus, transfers};
use crate::{
    files::Location,
    pane::{Nav, Side},
    ui::{
        actions::{Action, Cx},
        icons::Icon,
        model::crumbs,
        state::Dialog,
        theme::{Palette, face, metric},
        widgets::{
            button::{self, IconButton},
            field::Field,
            menu, motion, rect, row, surface, text,
        },
    },
};
use eframe::egui::*;

/// The last component of a path, for naming a folder in passing.
pub fn leaf_name(location: &Location) -> String {
    match location {
        Location::Local(path) => path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string()),
        Location::Remote(path) => path.rsplit('/').next().unwrap_or(path).to_owned(),
    }
}

pub fn show(ui: &mut Ui, area: Rect, side: Side, cx: &mut Cx) {
    let ui = &mut surface::region(ui, area, side);
    // A press anywhere in a pane makes it the active one. The send control is exempt,
    // or pressing its far half would switch panes before sending.
    let send = Rect::from_center_size(cx.view.frame.seam, Vec2::splat(38.));
    let pressed = ui.input(|i| {
        i.pointer.any_pressed()
            && i.pointer
                .interact_pos()
                .is_some_and(|at| area.contains(at) && !send.contains(at))
    });
    if pressed && cx.view.dialog.is_none() && !Popup::is_any_open(ui.ctx()) {
        cx.emit(Action::Focus(side));
    }
    let bar = area.with_max_y(area.top() + metric::TOOLBAR);
    toolbar(ui, bar, side, cx);
    if let Some(opened) = cx.view.opened[side as usize] {
        let t = motion::reveal(ui, opened.elapsed().as_secs_f32());
        ui.multiply_opacity(0.65 + 0.35 * t);
    }
    file_list::show(ui, area.with_min_y(bar.bottom()), side, cx);
}

fn toolbar(ui: &mut Ui, bar: Rect, side: Side, cx: &mut Cx) {
    let app = cx.app;
    let pane = app.pane(side);
    let local = side == Side::Local;
    let frame = cx.view.frame;
    let y = bar.center().y;
    let slot = |x: f32| {
        rect(
            x,
            y - metric::CONTROL / 2.,
            metric::CONTROL,
            metric::CONTROL,
        )
    };
    // Both toolbars leave room for the send control on the seam.
    let clear = if frame.compact { 8. } else { 24. };
    let mut x = bar.left() + if local { 8. } else { clear };
    let mut right = bar.right() - if local { clear } else { 8. };

    if local && !frame.sidebar && !frame.compact {
        // Without the sidebar its two jobs move here, well away from the send control.
        if ui.ctx().content_rect().width() >= metric::SIDEBAR_FROM {
            if IconButton::new(Icon::Sidebar, "Show sidebar")
                .show(ui, slot(x))
                .clicked()
            {
                cx.view.sidebar = Some(true);
            }
            x += metric::CONTROL;
        }
        transfers::button(ui, slot(x), cx);
        x += metric::CONTROL + 4.;
    }

    let more =
        IconButton::new(Icon::More, "Folder options").show(ui, slot(right - metric::CONTROL));
    menu::popup(&more).show(|ui| menus::folder(ui, side, cx));
    right -= metric::CONTROL + 2.;

    if cx.view.search == Some(side) {
        filter(
            ui,
            Rect::from_min_max(pos2(x, y - 14.), pos2(right, y + 14.)),
            side,
            cx,
        );
        return;
    }
    if IconButton::new(Icon::Search, "Filter files")
        .show(ui, slot(right - metric::CONTROL))
        .clicked()
    {
        if let Some(other) = cx.view.search.take() {
            cx.emit(Action::Filter(other, String::new()));
        }
        cx.view.open_search(side);
        cx.emit(Action::Focus(side));
    }
    right -= metric::CONTROL + 6.;

    for (icon, label, nav, enabled) in [
        (Icon::Back, "Back", Nav::Back, !pane.back.is_empty()),
        (
            Icon::Forward,
            "Forward",
            Nav::Forward,
            !pane.forward.is_empty(),
        ),
    ] {
        if IconButton::new(icon, label)
            .enabled(enabled)
            .show(ui, slot(x))
            .clicked()
        {
            cx.emit(Action::History(side, nav));
        }
        x += metric::CONTROL;
    }

    if !frame.compact {
        x += 4.;
        let name = if local { "Local" } else { app.target.as_str() };
        let wide = button::chip_width(ui, name).min((right - x - 60.).clamp(72., 200.));
        let area = rect(x, y - 14., wide, metric::CONTROL);
        let chip = button::chip(
            ui,
            area,
            if local { Icon::Laptop } else { Icon::Host },
            name,
            !local,
        );
        menu::popup(&chip).show(|ui| {
            if local {
                menus::places(ui, cx);
            } else {
                menus::host(ui, cx);
            }
        });
        x += wide + 6.;
    }
    trail(
        ui,
        Rect::from_min_max(pos2(x, y - 14.), pos2(right, y + 14.)),
        side,
        cx,
    );
}

/// The path as steps you can click. The empty space after it opens the location field.
fn trail(ui: &mut Ui, area: Rect, side: Side, cx: &mut Cx) {
    let p = Palette::get(ui);
    let app = cx.app;
    let pane = app.pane(side);
    let y = area.center().y;
    let end = area.right();
    let mut x = area.left();
    let steps = crumbs::trail(&pane.path, &pane.home);
    let count = steps.len();
    let face_of = |i: usize| {
        if i + 1 == count {
            face::body_strong()
        } else {
            face::body()
        }
    };
    let widths: Vec<f32> = steps
        .iter()
        .enumerate()
        .map(|(i, step)| text::measure(ui, &step.name, face_of(i)) + 10.)
        .collect();
    const SLASH: f32 = 10.;
    // Keep the end of the path. Earlier steps fold into a menu.
    let mut first = count - 1;
    let mut room = end - x - widths[first];
    while first > 0 && room >= widths[first - 1] + SLASH {
        first -= 1;
        room -= widths[first] + SLASH;
    }
    let slash = |ui: &Ui, x: f32| {
        text::label(
            ui,
            pos2(x, y),
            Align2::CENTER_CENTER,
            "/",
            face::body(),
            p.ink_4,
        );
    };
    if first > 0 && room > 40. {
        let folded =
            IconButton::new(Icon::More, "Parent folders").show(ui, rect(x, y - 13., 24., 26.));
        menu::popup(&folded).show(|ui| {
            menu::begin(ui, 204.);
            for step in &steps[..first] {
                if menu::item(ui, Icon::Folder, &step.name, "") {
                    cx.emit(Action::Navigate(side, step.location.clone()));
                    ui.close();
                }
            }
        });
        slash(ui, x + 29.);
        x += 34.;
    }
    for (i, step) in steps.iter().enumerate().skip(first) {
        let last = i + 1 == count;
        let block = rect(x, y - 13., widths[i].min(end - x), 26.);
        let response = ui
            .interact(block, ui.make_persistent_id(("crumb", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(step.location.label());
        if response.hovered() {
            row::fill(ui, block, row::Fill::Hover, false);
        }
        text::clipped(
            ui,
            block.shrink2(vec2(5., 0.)),
            &step.name,
            face_of(i),
            if (last && app.active == side) || response.hovered() {
                p.ink
            } else {
                p.ink_2
            },
        );
        if response.clicked() {
            if last {
                cx.view.ask(Dialog::GoTo(side), pane.path.label());
            } else {
                cx.emit(Action::Navigate(side, step.location.clone()));
            }
        }
        x += block.width();
        if !last && step.name != "/" {
            slash(ui, x + SLASH / 2.);
            x += SLASH;
        }
    }
    if end > x
        && ui
            .interact(
                Rect::from_min_max(pos2(x, area.top()), area.max),
                ui.make_persistent_id("location"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::Text)
            .on_hover_text("Go to folder")
            .clicked()
    {
        cx.view.ask(Dialog::GoTo(side), pane.path.label());
    }
}

/// The toolbar turned into a field that narrows the list as you type.
fn filter(ui: &mut Ui, area: Rect, side: Side, cx: &mut Cx) {
    let focus = std::mem::take(&mut cx.view.focus_search);
    let out = Field::new(&mut cx.view.search_text, "Filter files", face::body())
        .lead(Icon::Search)
        .trailing(metric::CONTROL)
        .focus(focus)
        .salt("filter")
        .show(ui, area);
    if out.changed {
        cx.emit(Action::Filter(side, cx.view.search_text.clone()));
    }
    let close = Rect::from_center_size(area.right_center() - vec2(15., 0.), Vec2::splat(24.));
    if IconButton::new(Icon::Close, "Close filter")
        .show(ui, close)
        .clicked()
        || ui.input(|i| i.key_pressed(Key::Escape))
    {
        cx.view.search = None;
        cx.view.search_text.clear();
        cx.emit(Action::Filter(side, String::new()));
    }
}
