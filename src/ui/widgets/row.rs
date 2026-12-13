//! The background of a list row, and the caption above a group of rows.
use super::text;
use crate::ui::theme::{Palette, face, metric};
use eframe::egui::*;

/// Why a row is filled.
#[derive(Clone, Copy, PartialEq)]
pub enum Fill {
    Hover,
    /// The place you are in. Used in the sidebar.
    Current,
    /// Chosen. Neighbouring chosen rows join into one block.
    Selected {
        active: bool,
        joins_above: bool,
        joins_below: bool,
    },
}

pub fn fill(ui: &Ui, area: Rect, fill: Fill, on_side: bool) {
    let p = Palette::get(ui);
    let r = metric::RADIUS;
    match fill {
        Fill::Hover => {
            let ink = if on_side { p.hover_side } else { p.hover };
            ui.painter().rect_filled(area, r, ink);
        }
        Fill::Current => {
            ui.painter().rect_filled(area, r, p.pill);
        }
        Fill::Selected {
            active,
            joins_above,
            joins_below,
        } => {
            let top = if joins_above { 0 } else { r };
            let bottom = if joins_below { 0 } else { r };
            ui.painter().rect_filled(
                area,
                CornerRadius {
                    nw: top,
                    ne: top,
                    sw: bottom,
                    se: bottom,
                },
                if active { p.selected } else { p.selected_idle },
            );
        }
    }
}

/// A quiet caption sitting on the bottom of `area`, above a group.
pub fn caption(ui: &Ui, area: Rect, label: &str) -> Rect {
    text::label(
        ui,
        area.left_bottom() + vec2(8., -7.),
        Align2::LEFT_BOTTOM,
        label,
        face::caption(),
        Palette::get(ui).ink_3,
    )
}

/// A text action at the right end of a caption, such as Clear.
pub fn caption_action(ui: &Ui, area: Rect, label: &str) -> Response {
    let p = Palette::get(ui);
    let wide = text::measure(ui, label, face::caption()) + 16.;
    let hit = Rect::from_min_max(
        pos2(area.right() - wide, area.bottom() - 26.),
        pos2(area.right(), area.bottom() - 2.),
    );
    let response = ui
        .interact(
            hit,
            ui.make_persistent_id(("caption action", label)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    text::label(
        ui,
        pos2(hit.right() - 8., area.bottom() - 7.),
        Align2::RIGHT_BOTTOM,
        label,
        face::caption(),
        if response.hovered() { p.ink } else { p.ink_2 },
    );
    response
}
