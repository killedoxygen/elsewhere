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

mod trail;
use trail::trail;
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
