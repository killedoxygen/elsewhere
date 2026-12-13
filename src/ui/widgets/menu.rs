//! Rows inside a popup. Groups are set apart by air, never by a rule.
use super::{rect, row, text};
use crate::ui::{
    icons::{self, Icon},
    theme::{Palette, face, metric},
};
use eframe::egui::*;

/// A popup anchored to the control that opened it.
pub fn popup(opener: &Response) -> Popup<'_> {
    Popup::menu(opener).gap(6.)
}

/// Prepares a popup `Ui` for menu rows of this width.
pub fn begin(ui: &mut Ui, width: f32) {
    ui.set_width(width);
    ui.spacing_mut().item_spacing.y = 0.;
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Plain,
    /// Moves files: the only cobalt row.
    Send,
    Danger,
}

pub struct Item<'a> {
    icon: Icon,
    label: &'a str,
    hint: &'a str,
    kind: Kind,
    checked: bool,
}

impl<'a> Item<'a> {
    pub fn new(icon: Icon, label: &'a str) -> Self {
        Self {
            icon,
            label,
            hint: "",
            kind: Kind::Plain,
            checked: false,
        }
    }
    /// Quiet text at the right end: a shortcut or an address.
    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = hint;
        self
    }
    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }
    pub fn show(self, ui: &mut Ui) -> Response {
        let p = Palette::get(ui);
        let (area, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), metric::ROW), Sense::click());
        if response.hovered() || response.has_focus() {
            row::fill(ui, area, row::Fill::Hover, false);
        }
        let (glyph, ink) = match self.kind {
            Kind::Plain => (p.ink_2, p.ink),
            Kind::Send => (p.accent, p.accent),
            Kind::Danger => (p.danger, p.danger),
        };
        icons::paint(ui, area.left_center() + vec2(16., 0.), self.icon, glyph);
        let mut right = area.right() - 8.;
        if self.checked {
            icons::paint(ui, pos2(right - 8., area.center().y), Icon::Check, p.accent);
            right -= 26.;
        } else if !self.hint.is_empty() {
            let hint = text::label(
                ui,
                pos2(right, area.center().y),
                Align2::RIGHT_CENTER,
                self.hint,
                face::detail(),
                p.ink_3,
            );
            right = hint.left() - 12.;
        }
        text::clipped(
            ui,
            Rect::from_min_max(
                pos2(area.left() + 34., area.top()),
                pos2(right, area.bottom()),
            ),
            self.label,
            face::body(),
            ink,
        );
        response.on_hover_cursor(CursorIcon::PointingHand)
    }
}

/// A plain row. True when it was chosen.
pub fn item(ui: &mut Ui, icon: Icon, label: &str, hint: &str) -> bool {
    Item::new(icon, label).hint(hint).show(ui).clicked()
}

pub fn caption(ui: &mut Ui, label: &str) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.), Sense::hover());
    text::label(
        ui,
        area.left_center() + vec2(8., 0.),
        Align2::LEFT_CENTER,
        label,
        face::caption(),
        Palette::get(ui).ink_3,
    );
}

/// A line of quiet text, for saying who or what the menu is about.
pub fn note(ui: &mut Ui, icon: Icon, words: &str) {
    let p = Palette::get(ui);
    let (area, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), metric::ROW), Sense::hover());
    icons::paint(ui, area.left_center() + vec2(16., 0.), icon, p.accent);
    text::clipped(
        ui,
        Rect::from_min_max(
            area.left_top() + vec2(34., 0.),
            area.right_bottom() - vec2(8., 0.),
        ),
        words,
        face::detail(),
        p.ink_2,
    );
    response.on_hover_text(words.to_owned());
}

pub fn gap(ui: &mut Ui) {
    ui.add_space(6.);
}

/// A few choices that fit on one line are a switch, not a list.
/// Returns the index that was just chosen.
pub fn switch(ui: &mut Ui, choices: &[&str], current: usize) -> Option<usize> {
    let p = Palette::get(ui);
    let (track, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), metric::ROW), Sense::hover());
    let track = track.shrink2(vec2(1., 0.));
    ui.painter().rect_filled(track, metric::RADIUS, p.hover);
    let each = (track.width() - 4.) / choices.len() as f32;
    let mut chosen = None;
    for (i, label) in choices.iter().enumerate() {
        let part = rect(
            track.left() + 2. + each * i as f32,
            track.top() + 2.,
            each,
            metric::ROW - 4.,
        );
        let response = ui
            .interact(
                part,
                ui.make_persistent_id(("switch", *label)),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let on = i == current;
        if on {
            ui.painter()
                .rect(part, 5, p.raised, (1., p.line_strong), StrokeKind::Inside);
        }
        text::label(
            ui,
            part.center(),
            Align2::CENTER_CENTER,
            label,
            if on {
                face::strong(12.)
            } else {
                face::detail()
            },
            if on || response.hovered() {
                p.ink
            } else {
                p.ink_2
            },
        );
        if response.clicked() && !on {
            chosen = Some(i);
        }
    }
    chosen
}
