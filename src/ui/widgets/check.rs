//! A tick box. Ink when ticked: choosing rows in a list is not sending them yet.
use crate::ui::{
    icons::{self, Icon},
    theme::Palette,
};
use eframe::egui::*;

pub const SIDE: f32 = 16.;

pub fn paint(ui: &Ui, center: Pos2, ticked: bool, enabled: bool) {
    let p = Palette::get(ui);
    let area = Rect::from_center_size(center, Vec2::splat(SIDE));
    if !enabled {
        ui.painter()
            .rect_stroke(area, 5, (1., p.line), StrokeKind::Inside);
    } else if ticked {
        ui.painter().rect_filled(area, 5, p.ink);
        icons::paint(ui, center, Icon::Check, p.surface);
    } else {
        ui.painter()
            .rect(area, 5, p.surface, (1., p.line_strong), StrokeKind::Inside);
    }
}
