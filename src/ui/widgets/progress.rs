//! A thin meter. With no fraction it sweeps to show work of unknown length.
use super::{motion, rect};
use crate::ui::theme::Palette;
use eframe::egui::*;

/// The filled part of `track` for this fraction, or a moving band without one.
pub fn filled(ui: &Ui, track: Rect, fraction: Option<f32>) -> Rect {
    if let Some(f) = fraction {
        track.with_max_x(track.left() + track.width() * f.clamp(0., 1.))
    } else if motion::reduced(ui) {
        Rect::from_center_size(track.center(), vec2(track.width() * 0.3, track.height()))
    } else {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(32));
        let t = (ui.input(|i| i.time) * 2.4).sin() as f32;
        rect(
            track.left() + (t + 1.) * 0.35 * track.width(),
            track.top(),
            track.width() * 0.3,
            track.height(),
        )
    }
}

pub fn meter(ui: &Ui, track: Rect, fraction: Option<f32>) {
    let p = Palette::get(ui);
    ui.painter().rect_filled(track, 1, p.track);
    ui.painter()
        .rect_filled(filled(ui, track, fraction), 1, p.accent_fill);
}
