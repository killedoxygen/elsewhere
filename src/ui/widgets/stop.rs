//! One end of a copy on a single line: which machine, then where on it.
//! The end of a path says more than its start, so the start is what gets cut.
use super::text;
use crate::ui::{
    icons::{self, Icon},
    theme::{Palette, face, metric},
};
use eframe::egui::*;

pub struct Stop<'a> {
    /// `None` is this computer.
    pub host: Option<&'a str>,
    pub path: &'a str,
}

pub fn show(ui: &mut Ui, stop: &Stop<'_>, strong: bool) {
    let (area, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), metric::ROW - 4.), Sense::hover());
    paint(ui, area, stop, strong);
}

/// The same line inside an area the caller already owns.
pub fn paint(ui: &Ui, area: Rect, stop: &Stop<'_>, strong: bool) {
    let p = Palette::get(ui);
    let response = ui.interact(
        area,
        ui.make_persistent_id(("stop", stop.host, stop.path)),
        Sense::hover(),
    );
    icons::paint(
        ui,
        area.left_center() + vec2(10., 0.),
        if stop.host.is_some() {
            Icon::Host
        } else {
            Icon::Laptop
        },
        if strong { p.ink } else { p.ink_2 },
    );
    let mut x = area.left() + 28.;
    if let Some(host) = stop.host {
        let font = face::body_strong();
        let width = text::measure(ui, host, font.clone()).min(area.width() * 0.48);
        text::clipped(
            ui,
            area.with_min_x(x).with_max_x(x + width + 1.),
            host,
            font,
            p.ink,
        );
        x += width + 8.;
    }
    text::clipped_head(
        ui,
        Rect::from_min_max(pos2(x, area.top()), area.right_bottom()),
        stop.path,
        face::body(),
        if strong { p.ink } else { p.ink_2 },
    );
    response.on_hover_text(match stop.host {
        Some(host) => format!("{host}:{}", stop.path),
        None => stop.path.to_owned(),
    });
}
