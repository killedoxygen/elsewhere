//! Everything you can press.
use super::{row, surface, text};
use crate::ui::{
    icons::{self, Icon},
    theme::{Palette, face, metric},
};
use eframe::egui::*;

/// A square control holding one glyph. The label names it for the pointer and for assistive tech.
pub struct IconButton<'a> {
    icon: Icon,
    label: &'a str,
    enabled: bool,
    on_side: bool,
}

impl<'a> IconButton<'a> {
    pub fn new(icon: Icon, label: &'a str) -> Self {
        Self {
            icon,
            label,
            enabled: true,
            on_side: false,
        }
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    /// The button sits on the sidebar tone, which needs its own hover fill.
    pub fn on_side(mut self) -> Self {
        self.on_side = true;
        self
    }
    pub fn show(self, ui: &Ui, area: Rect) -> Response {
        let p = Palette::get(ui);
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = ui.interact(area, ui.make_persistent_id((self.icon, self.label)), sense);
        let lit = self.enabled && (response.hovered() || response.has_focus());
        if lit {
            row::fill(ui, area, row::Fill::Hover, self.on_side);
        }
        let ink = if !self.enabled {
            p.ink_4
        } else if lit {
            p.ink
        } else {
            p.ink_2
        };
        icons::paint(ui, area.center(), self.icon, ink);
        if self.enabled {
            response
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(self.label.to_owned())
        } else {
            response
        }
    }
}

/// How much a button asks for attention.
#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    /// The one thing this surface is for. Ink, not cobalt.
    Primary,
    Quiet,
    Danger,
}

/// A labelled button filling `area`.
pub fn button(ui: &Ui, area: Rect, label: &str, tone: Tone) -> Response {
    let p = Palette::get(ui);
    let response = ui
        .interact(
            area,
            ui.make_persistent_id(("button", label)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    let lit = response.hovered() || response.has_focus();
    let r = metric::RADIUS;
    let ink = match tone {
        Tone::Primary => {
            ui.painter().rect_filled(area, r, p.ink);
            p.surface
        }
        Tone::Danger => {
            ui.painter().rect_filled(area, r, p.danger);
            p.on_danger
        }
        Tone::Quiet => {
            if lit {
                ui.painter().rect_filled(area, r, p.hover);
            }
            ui.painter()
                .rect_stroke(area, r, (1., p.line_strong), StrokeKind::Inside);
            p.ink
        }
    };
    if lit && tone != Tone::Quiet {
        ui.painter()
            .rect_filled(area, r, p.surface.gamma_multiply(0.14));
    }
    text::label(
        ui,
        area.center(),
        Align2::CENTER_CENTER,
        label,
        face::body_strong(),
        ink,
    );
    response
}

/// Width a button needs for its label.
pub fn button_width(ui: &Ui, label: &str) -> f32 {
    text::measure(ui, label, face::body_strong()) + 24.
}

/// A pill tab. Returns its response and the width it took.
pub fn tab(
    ui: &Ui,
    left_center: Pos2,
    label: &str,
    lead: Option<Icon>,
    selected: bool,
    badge: Option<(String, Color32)>,
) -> (Response, f32) {
    let p = Palette::get(ui);
    let face = if selected {
        face::body_strong()
    } else {
        face::body()
    };
    let words = text::measure(ui, label, face.clone());
    let lead_width = if lead.is_some() { 22. } else { 0. };
    let badge_width = badge.as_ref().map_or(0., |(n, _)| {
        text::measure(ui, n, face::strong(11.)).max(7.) + 16.
    });
    let wide = lead_width + words + badge_width + 20.;
    let area = Rect::from_min_size(left_center - vec2(0., 14.), vec2(wide, metric::CONTROL));
    let response = ui
        .interact(area, ui.make_persistent_id(("tab", label)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if selected {
        ui.painter().rect_filled(area, 14, p.pill);
    }
    let ink = if selected || response.hovered() {
        p.ink
    } else {
        p.ink_2
    };
    let mut x = area.left() + 10.;
    if let Some(icon) = lead {
        icons::paint(ui, pos2(x + 8., area.center().y), icon, ink);
        x += lead_width;
    }
    text::label(
        ui,
        pos2(x, area.center().y),
        Align2::LEFT_CENTER,
        label,
        face,
        ink,
    );
    if let Some((count, fill)) = badge {
        let at = pos2(area.right() - 8. - (badge_width - 6.) / 2., area.center().y);
        ui.painter().rect_filled(
            Rect::from_center_size(at, vec2(badge_width - 6., 17.)),
            9,
            fill,
        );
        text::label(
            ui,
            at,
            Align2::CENTER_CENTER,
            &count,
            face::strong(11.),
            Color32::WHITE,
        );
    }
    (response, wide)
}

/// The source of a pane: a filled pill that opens a menu.
pub fn chip(ui: &Ui, area: Rect, lead: Icon, label: &str, tinted: bool) -> Response {
    let p = Palette::get(ui);
    let response = ui
        .interact(area, ui.make_persistent_id("chip"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
    ui.painter()
        .rect_filled(area, 14, if tinted { p.selected } else { p.hover });
    if (response.hovered() || open) && !tinted {
        ui.painter().rect_filled(area, 14, p.pill);
    }
    if response.has_focus() {
        surface::focus_ring(ui, area, 14);
    }
    icons::paint(
        ui,
        area.left_center() + vec2(18., 0.),
        lead,
        if tinted { p.accent } else { p.ink },
    );
    text::clipped(
        ui,
        Rect::from_min_max(
            area.left_top() + vec2(34., 0.),
            area.right_bottom() - vec2(24., 0.),
        ),
        label,
        face::body_strong(),
        p.ink,
    );
    icons::paint(
        ui,
        area.right_center() - vec2(14., 0.),
        Icon::ChevronDown,
        p.ink_3,
    );
    response
}

/// Width a chip needs for its label.
pub fn chip_width(ui: &Ui, label: &str) -> f32 {
    text::measure(ui, label, face::body_strong()) + 60.
}

/// The one control between the panes. Cobalt only while there is something to send.
pub fn send(ui: &Ui, center: Pos2, icon: Icon, armed: bool, tip: &str) -> Response {
    let p = Palette::get(ui);
    let response = ui.interact(
        Rect::from_center_size(center, Vec2::splat(34.)),
        ui.make_persistent_id("send"),
        Sense::click(),
    );
    let ctx = ui.ctx();
    let on = ctx.animate_bool_responsive(response.id.with("armed"), armed);
    let hover = ctx.animate_bool_responsive(response.id.with("hover"), armed && response.hovered());
    let press = ctx.animate_bool_responsive(
        response.id.with("press"),
        armed && response.is_pointer_button_down_on(),
    );
    ui.painter().circle(
        center,
        14. + hover - 2. * press,
        p.surface
            .lerp_to_gamma(p.accent_fill, on)
            .lerp_to_gamma(Color32::WHITE, 0.10 * hover),
        Stroke::new(1., p.line_strong.gamma_multiply(1. - on)),
    );
    icons::paint(ui, center, icon, p.ink_3.lerp_to_gamma(Color32::WHITE, on));
    let response = if armed {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    };
    response.on_hover_text(tip.to_owned())
}
