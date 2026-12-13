//! Single lines of text, measured and painted without layout.
use eframe::egui::*;

pub fn measure(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER)
        .size()
        .x
}

/// Paints `text` anchored at `at` and returns the area it covered.
pub fn label(ui: &Ui, at: Pos2, anchor: Align2, text: &str, font: FontId, ink: Color32) -> Rect {
    ui.painter().text(at, anchor, text, font, ink)
}

/// Paints `text` on one line inside `area`, cut off at its right edge.
pub fn clipped(ui: &Ui, area: Rect, text: &str, font: FontId, ink: Color32) {
    if area.width() < 4. {
        return;
    }
    let mut job = text::LayoutJob::simple_singleline(text.replace(['\n', '\r'], " "), font, ink);
    job.wrap.max_width = area.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    let at = area.left_center() - vec2(0., galley.size().y / 2.);
    ui.painter().with_clip_rect(area).galley(at, galley, ink);
}

/// Paints a paragraph wrapped to `width` and returns its height.
pub fn paragraph(ui: &Ui, at: Pos2, width: f32, text: &str, font: FontId, ink: Color32) -> f32 {
    let mut job = text::LayoutJob::simple(text.to_owned(), font, ink, width);
    job.sections[0].format.line_height = Some(19.);
    let galley = ui.painter().layout_job(job);
    let height = galley.size().y;
    ui.painter().galley(at, galley, ink);
    height
}
