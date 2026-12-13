//! Connected: the sidebar, the two panes, and the one control between them.
use super::{pane, sidebar, transfers};
use crate::{
    pane::Side,
    ui::{
        actions::{Action, Cx},
        icons::Icon,
        theme::{Palette, face, metric},
        widgets::{button, rect, surface, text},
    },
};
use eframe::egui::*;

pub fn show(ui: &mut Ui, bounds: Rect, cx: &mut Cx) {
    let compact = bounds.width() < metric::COMPACT_BELOW;
    let with_sidebar =
        !compact && bounds.width() >= metric::SIDEBAR_FROM && cx.view.sidebar.unwrap_or(true);
    cx.view.frame.compact = compact;
    cx.view.frame.sidebar = with_sidebar;

    let mut body = bounds;
    if with_sidebar {
        body.min.x += metric::SIDEBAR;
    }
    if compact {
        let strip = bounds.with_max_y(bounds.top() + metric::TOOLBAR);
        cx.view.frame.seam = pos2(strip.right() - 22., strip.center().y);
        body.min.y = strip.bottom();
        pane::show(ui, body, cx.app.active, cx);
        switcher(ui, strip, cx);
    } else {
        let share = cx.view.split.unwrap_or(0.5);
        let seam = body.left()
            + (body.width() * share)
                .round()
                .clamp(metric::PANE_MIN, body.width() - metric::PANE_MIN);
        cx.view.frame.seam = pos2(seam, body.top() + metric::TOOLBAR / 2.);
        let local = body.with_max_x(seam);
        let remote = body.with_min_x(seam);
        pane::show(ui, local, Side::Local, cx);
        pane::show(ui, remote, Side::Remote, cx);
        divider(ui, body, seam, cx);
        drag_and_drop(ui, local, remote, cx);
    }
    if with_sidebar {
        sidebar::show(ui, bounds.with_max_x(body.left()), cx);
    }
    send(ui, cx);
}

/// The rule between the panes. Dragging it resizes them, a double click evens them out.
fn divider(ui: &Ui, body: Rect, seam: f32, cx: &mut Cx) {
    let p = Palette::get(ui);
    // Widen the hit target without widening the rule.
    let grip = Rect::from_min_max(
        pos2(seam - 3., body.top() + metric::TOOLBAR),
        pos2(seam + 3., body.bottom()),
    );
    let grab = ui
        .interact(
            grip,
            ui.make_persistent_id("divider"),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(CursorIcon::ResizeHorizontal);
    if grab.dragged()
        && let Some(at) = grab.interact_pointer_pos()
    {
        cx.view.split = Some(((at.x - body.left()) / body.width()).clamp(0., 1.));
    }
    if grab.double_clicked() {
        cx.view.split = None;
    }
    surface::rule(
        ui,
        pos2(seam, body.top()),
        pos2(seam, body.bottom()),
        if grab.dragged() || grab.hovered() {
            p.accent
        } else {
            p.line
        },
    );
}

/// The one control that lives between here and elsewhere. It sits on the rule.
fn send(ui: &Ui, cx: &mut Cx) {
    let side = cx.app.active;
    let armed = !cx.app.pane(side).selected.is_empty();
    let upload = side == Side::Local;
    let (icon, tip) = match (armed, upload) {
        (false, _) => (Icon::Swap, "Select files to send them across"),
        (true, true) => (Icon::ArrowRight, "Upload selection"),
        (true, false) => (Icon::ArrowLeft, "Download selection"),
    };
    if button::send(ui, cx.view.frame.seam, icon, armed, tip).clicked() && armed {
        cx.emit(Action::Send(side));
    }
}

/// In a narrow window one strip chooses which pane you are looking at.
fn switcher(ui: &mut Ui, strip: Rect, cx: &mut Cx) {
    let p = Palette::get(ui);
    ui.painter().rect_filled(strip, 0, p.side);
    surface::rule_below(ui, strip);
    let y = strip.center().y;
    let mut x = strip.left() + 8.;
    let host = cx.app.target.clone();
    for (side, label, icon) in [
        (Side::Local, "Local", Icon::Laptop),
        (Side::Remote, host.as_str(), Icon::Host),
    ] {
        // Long host names give way to the controls on the right.
        let room = strip.right() - x - 100.;
        let shown = fit(ui, label, room - 50.);
        let (tab, wide) = button::tab(
            ui,
            pos2(x, y),
            &shown,
            Some(icon),
            cx.app.active == side,
            None,
        );
        if tab.clicked() {
            cx.emit(Action::Focus(side));
        }
        x += wide + 2.;
    }
    let slot = rect(
        cx.view.frame.seam.x - 20. - metric::CONTROL,
        y - metric::CONTROL / 2.,
        metric::CONTROL,
        metric::CONTROL,
    );
    transfers::button(ui, slot, cx);
}

/// Shortens `label` with an ellipsis until it fits `width`.
fn fit(ui: &Ui, label: &str, width: f32) -> String {
    if text::measure(ui, label, face::body_strong()) <= width {
        return label.to_owned();
    }
    let mut shown: String = label.to_owned();
    while shown.chars().count() > 3 {
        shown.pop();
        if text::measure(ui, &format!("{shown}…"), face::body_strong()) <= width {
            break;
        }
    }
    format!("{shown}…")
}

/// Dragging rows, or files from outside the window, onto the other pane sends them.
fn drag_and_drop(ui: &Ui, local: Rect, remote: Rect, cx: &mut Cx) {
    if cx.view.dialog.is_some() {
        cx.view.drag = None;
        return;
    }
    let p = Palette::get(ui);
    let from_outside = ui.input(|i| !i.raw.hovered_files.is_empty());
    let Some(source) = cx.view.drag.or(from_outside.then_some(Side::Local)) else {
        return;
    };
    let target = if source == Side::Local { remote } else { local };
    let over = ui.input(|i| i.pointer.latest_pos().is_some_and(|at| target.contains(at)));
    if (over || from_outside) && cx.view.drop_folder.is_none() {
        ui.painter()
            .rect_filled(target, 0, p.selected.gamma_multiply(0.6));
        ui.painter()
            .rect_stroke(target, 0, (1.5, p.accent), StrokeKind::Inside);
        let words = if source == Side::Local {
            "Drop to upload"
        } else {
            "Drop to download"
        };
        let badge = Rect::from_center_size(target.center(), vec2(150., 32.));
        ui.painter().rect_filled(badge, 16, p.accent_fill);
        text::label(
            ui,
            badge.center(),
            Align2::CENTER_CENTER,
            words,
            face::body_strong(),
            Color32::WHITE,
        );
    }
    if ui.input(|i| i.pointer.any_released() || !i.pointer.any_down()) {
        if over && cx.view.drag.is_some() {
            if let Some(to) = cx.view.drop_folder.clone() {
                cx.emit(Action::SendTo(source, to));
            } else {
                cx.emit(Action::Send(source));
            }
        }
        cx.view.drag = None;
    }
}
