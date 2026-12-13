//! Motion that respects the reduce-motion preference through egui's animation time.
use eframe::egui::*;

/// Eases from 0 to 1 over the animation time, then stops asking for frames.
pub fn reveal(ui: &Ui, age: f32) -> f32 {
    let duration = ui.style().animation_time;
    if age >= duration {
        1.
    } else {
        ui.ctx().request_repaint();
        emath::easing::cubic_out(age / duration)
    }
}

pub fn reduced(ui: &Ui) -> bool {
    ui.style().animation_time == 0.
}
