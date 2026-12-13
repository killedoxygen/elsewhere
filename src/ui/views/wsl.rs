//! Linux distributions on this Windows machine, listed only when asked for.
use crate::ui::{
    actions::{Action, Cx},
    icons::{self, Icon},
    theme::{Palette, face, metric},
    widgets::{field::Focus, row, text},
};
use eframe::egui::*;

pub fn show(ui: &mut Ui, take: &dyn Fn(&mut Ui, f32) -> Rect, cx: &mut Cx) {
    let p = Palette::get(ui);
    let title = take(ui, 34.);
    row::caption(ui, title, "Windows Subsystem for Linux");
    let ask = if cx.app.distros.is_empty() {
        "Show distributions"
    } else {
        "Look again"
    };
    if row::caption_action(ui, title, ask).clicked() {
        cx.emit(Action::Wsl(None));
    }
    for distro in &cx.app.distros {
        let address = format!("wsl://{distro}/");
        let area = take(ui, metric::ROW + 4.);
        let response = ui
            .interact(area, ui.make_persistent_id(("wsl", distro)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if response.hovered() || cx.view.address.starts_with(&address) {
            row::fill(ui, area, row::Fill::Hover, false);
        }
        icons::paint(ui, area.left_center() + vec2(18., 0.), Icon::Host, p.ink_2);
        text::clipped(
            ui,
            Rect::from_min_max(
                area.left_top() + vec2(36., 0.),
                area.right_bottom() - vec2(10., 0.),
            ),
            distro,
            face::body(),
            p.ink,
        );
        if response.clicked() {
            cx.view.address = address;
            cx.view.connect.focus = Focus::Take;
            cx.view.connect.cursor = None;
            cx.emit(Action::Wsl(Some(distro.clone())));
        }
    }
}
