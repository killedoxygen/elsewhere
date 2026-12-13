//! Regions, the rules between them, and surfaces lifted above them.
use crate::ui::theme::Palette;
use eframe::egui::*;

/// A child `Ui` confined to `area`.
pub fn region(ui: &mut Ui, area: Rect, salt: impl AsIdSalt) -> Ui {
    let mut child = ui.new_child(UiBuilder::new().id_salt(salt).max_rect(area));
    child.set_clip_rect(area.intersect(ui.clip_rect()));
    child
}

/// One hairline between two regions, kept wholly inside the clip rectangle.
pub fn rule(ui: &Ui, from: Pos2, to: Pos2, ink: Color32) {
    let pixel = 1. / ui.ctx().pixels_per_point();
    let mut bounds = Rect::from_two_pos(from, to);
    if from.x == to.x {
        bounds.min.x -= pixel;
    } else {
        bounds.min.y -= pixel;
    }
    ui.painter().rect_filled(bounds, 0, ink);
}

/// The rule along the bottom edge of `area`.
pub fn rule_below(ui: &Ui, area: Rect) {
    rule(
        ui,
        area.left_bottom(),
        area.right_bottom(),
        Palette::get(ui).line,
    );
}

/// A surface that floats: toasts and anything else outside a popup.
pub fn lifted(ui: &Ui, area: Rect, radius: u8) {
    let visuals = ui.visuals();
    ui.painter()
        .add(visuals.popup_shadow.as_shape(area, radius));
    ui.painter().rect(
        area,
        radius,
        visuals.window_fill,
        visuals.window_stroke,
        StrokeKind::Outside,
    );
}

/// The cobalt ring a control wears while it has keyboard focus.
pub fn focus_ring(ui: &Ui, area: Rect, radius: u8) {
    ui.painter().rect_stroke(
        area,
        radius,
        (1.5, Palette::get(ui).accent),
        StrokeKind::Inside,
    );
}
