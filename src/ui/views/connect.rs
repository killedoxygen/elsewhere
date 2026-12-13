//! Before a connection there is no file manager, only the question of where to go.
//! The same field and list serve as a dialog once a host is connected.
mod chooser;
mod places;
use super::sidebar;
use crate::{
    tailscale::Devices,
    ui::{
        actions::{Action, Cx},
        icons::{self, Icon},
        model::picker::{self, Candidate, Source},
        theme::{Palette, face, metric},
        widgets::{
            button::{self, IconButton, Tone},
            field::{Field, Focus},
            progress, rect, row, surface, text,
        },
    },
};
use chooser::chooser;
use eframe::egui::*;
use places::{place, tailnet};

/// Widest the question and its answers grow.
const COLUMN: f32 = 560.;
const FIELD: f32 = 44.;
/// Rows here are a little taller than file rows. There are few of them and they are the page.
const ROW: f32 = 32.;
const GROUP: f32 = 34.;

/// The whole window, when nothing is connected.
pub fn page(ui: &mut Ui, bounds: Rect, cx: &mut Cx) {
    let p = Palette::get(ui);
    cx.view.frame = Default::default();
    icons::paint(
        ui,
        bounds.left_top() + vec2(24., 22.),
        Icon::MarkHere,
        p.ink,
    );
    icons::paint(
        ui,
        bounds.left_top() + vec2(24., 22.),
        Icon::MarkThere,
        p.accent,
    );
    if bounds.width() > 420. {
        text::label(
            ui,
            bounds.left_top() + vec2(42., 22.),
            Align2::LEFT_CENTER,
            "Elsewhere",
            face::body_strong(),
            p.ink,
        );
    }
    let options = IconButton::new(Icon::Sliders, "View options").show(
        ui,
        rect(
            bounds.right() - 8. - metric::CONTROL,
            bounds.top() + 8.,
            metric::CONTROL,
            metric::CONTROL,
        ),
    );
    sidebar::options(&options, cx);
    if !cx.app.jobs.is_empty() {
        super::transfers::button(
            ui,
            rect(
                bounds.right() - 66.,
                bounds.top() + 8.,
                metric::CONTROL,
                metric::CONTROL,
            ),
            cx,
        );
    }

    let wide = COLUMN.min(bounds.width() - 32.);
    let top = bounds.top() + if bounds.height() >= 620. { 92. } else { 56. };
    let column = Rect::from_min_max(
        pos2(bounds.center().x - wide / 2., top),
        pos2(bounds.center().x + wide / 2., bounds.bottom() - 44.),
    );
    if cx.app.connecting() {
        connecting(ui, column, cx);
        return;
    }
    text::label(
        ui,
        column.left_top() + vec2(6., 0.),
        Align2::LEFT_TOP,
        "Where to?",
        face::title(),
        p.ink,
    );
    chooser(ui, column.with_min_y(column.top() + 44.), true, cx);
    hints(ui, bounds);
}

/// The same chooser inside a dialog, for changing host while connected.
pub fn in_dialog(ui: &mut Ui, area: Rect, cx: &mut Cx) {
    chooser(ui, area, false, cx);
}

fn hints(ui: &Ui, bounds: Rect) {
    if bounds.height() < 520. {
        return;
    }
    let p = Palette::get(ui);
    let y = bounds.bottom() - 20.;
    let mut x = bounds.center().x - 92.;
    for (keys, words) in [(&["↑", "↓"][..], "Choose"), (&["↵"][..], "Connect")] {
        for key in keys {
            let cap = rect(x, y - 9., 18., 18.);
            ui.painter().rect_filled(cap, 5, p.hover);
            text::label(
                ui,
                cap.center(),
                Align2::CENTER_CENTER,
                key,
                face::regular(11.),
                p.ink_2,
            );
            x += 22.;
        }
        let label = text::label(
            ui,
            pos2(x + 4., y),
            Align2::LEFT_CENTER,
            words,
            face::caption(),
            p.ink_3,
        );
        x = label.right() + 22.;
    }
}

/// Said plainly while OpenSSH works. Its own prompts appear in their own window.
fn connecting(ui: &mut Ui, column: Rect, cx: &mut Cx) {
    let p = Palette::get(ui);
    text::clipped(
        ui,
        Rect::from_min_size(
            column.left_top() + vec2(6., 0.),
            vec2(column.width() - 12., 30.),
        ),
        &format!(
            "Connecting to {}",
            cx.app.opening.as_deref().unwrap_or(&cx.app.target)
        ),
        face::title(),
        p.ink,
    );
    let track = rect(column.left() + 6., column.top() + 52., 180., 3.);
    progress::meter(ui, track, None);
    let cancel = rect(column.left() + 6., track.bottom() + 22., 84., metric::ROW);
    if button::button(ui, cancel, "Cancel", Tone::Quiet).clicked() {
        cx.emit(Action::CancelConnect);
    }
}
