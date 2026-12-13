//! A short message that floats over the bottom of the window, then leaves.
use crate::ui::{
    actions::Cx,
    icons::Icon,
    theme::{Palette, face, metric},
    widgets::{button::IconButton, motion, rect, surface, text},
};
use eframe::egui::*;

/// How long a notice stays, in seconds.
const STAY: u64 = 8;

pub fn show(ui: &mut Ui, bounds: Rect, cx: &mut Cx) {
    let switching = cx.connected() && cx.app.connecting();
    let (message, since) = if let (true, Some(host), Some(started)) =
        (switching, &cx.app.opening, cx.view.connect_started)
    {
        (format!("Connecting to {host}…"), started)
    } else if let Some((message, since)) = &cx.view.notice
        && since.elapsed().as_secs() < STAY
    {
        (message.clone(), *since)
    } else {
        return;
    };
    let p = Palette::get(ui);
    let age = since.elapsed().as_secs_f32();
    let ui = &mut surface::region(ui, bounds, "notice");
    let appear = motion::reveal(ui, age);
    ui.multiply_opacity(appear);
    let wide = (text::measure(ui, &message, face::body()) + 60.).min(bounds.width() - 32.);
    let area = Rect::from_center_size(
        bounds.center_bottom() - vec2(0., 30. + 6. * appear),
        vec2(wide, 36.),
    );
    surface::lifted(ui, area, 10);
    text::clipped(
        ui,
        Rect::from_min_max(
            area.left_top() + vec2(14., 0.),
            area.right_bottom() - vec2(40., 0.),
        ),
        &message,
        face::body(),
        p.ink,
    );
    ui.interact(area, ui.make_persistent_id("notice"), Sense::hover())
        .on_hover_text(message);
    let close = rect(
        area.right() - 6. - metric::CONTROL,
        area.top() + 4.,
        metric::CONTROL,
        metric::CONTROL,
    );
    if IconButton::new(
        Icon::Close,
        if switching {
            "Cancel connection (Esc)"
        } else {
            "Dismiss"
        },
    )
    .show(ui, close)
    .clicked()
    {
        if switching {
            cx.emit(super::Action::CancelConnect);
        }
        cx.view.notice = None;
    }
}
