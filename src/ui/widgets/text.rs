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

/// Paints `text` on one line inside `area`. When it is too long the start gives way, not the end.
pub fn clipped_head(ui: &Ui, area: Rect, text: &str, font: FontId, ink: Color32) {
    if area.width() < 4. || text.is_empty() {
        return;
    }
    if measure(ui, text, font.clone()) <= area.width() {
        return clipped(ui, area, text, font, ink);
    }
    let all: Vec<char> = text.chars().collect();
    // Fewest characters dropped from the front that lets the rest fit behind an ellipsis.
    let (mut low, mut high) = (1, all.len());
    while low < high {
        let mid = (low + high) / 2;
        let tail: String = std::iter::once('…')
            .chain(all[mid..].iter().copied())
            .collect();
        if measure(ui, &tail, font.clone()) <= area.width() {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    let tail: String = std::iter::once('…')
        .chain(all[low..].iter().copied())
        .collect();
    clipped(ui, area, &tail, font, ink);
}
