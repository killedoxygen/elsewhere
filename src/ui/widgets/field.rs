//! A single-line text field with one edge and a cobalt ring on focus.
use super::surface;
use crate::ui::{
    icons::{self, Icon},
    theme::{Palette, metric},
};
use eframe::egui::*;

/// Whether a field should take the keyboard this frame.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Focus {
    #[default]
    Leave,
    /// Take focus and keep the caret where it was.
    Take,
    /// Take focus and select what is there, ready to be typed over.
    TakeAndSelect,
}

pub struct Field<'a> {
    value: &'a mut String,
    hint: &'a str,
    font: FontId,
    lead: Option<Icon>,
    radius: u8,
    /// Space kept free at the right end for a control drawn by the caller.
    trailing: f32,
    focus: Focus,
    salt: &'a str,
}

pub struct FieldResponse {
    pub response: Response,
    pub changed: bool,
    /// Enter was pressed while the field had focus.
    pub submitted: bool,
}

impl<'a> Field<'a> {
    pub fn new(value: &'a mut String, hint: &'a str, font: FontId) -> Self {
        Self {
            value,
            hint,
            font,
            lead: None,
            radius: metric::RADIUS,
            trailing: 0.,
            focus: Focus::Leave,
            salt: "field",
        }
    }
    pub fn lead(mut self, icon: Icon) -> Self {
        self.lead = Some(icon);
        self
    }
    pub fn radius(mut self, radius: u8) -> Self {
        self.radius = radius;
        self
    }
    pub fn trailing(mut self, width: f32) -> Self {
        self.trailing = width;
        self
    }
    pub fn focus(mut self, focus: Focus) -> Self {
        self.focus = focus;
        self
    }
    pub fn salt(mut self, salt: &'a str) -> Self {
        self.salt = salt;
        self
    }

    pub fn show(self, ui: &mut Ui, area: Rect) -> FieldResponse {
        let p = Palette::get(ui);
        ui.painter().rect(
            area,
            self.radius,
            p.surface,
            (1., p.line_strong),
            StrokeKind::Inside,
        );
        let mut inner = area.shrink2(vec2(10., 0.));
        if let Some(icon) = self.lead {
            icons::paint(ui, pos2(area.left() + 20., area.center().y), icon, p.ink_3);
            inner.min.x = area.left() + 36.;
        }
        inner.max.x -= self.trailing;
        let edit = TextEdit::singleline(self.value)
            .id_salt(self.salt)
            .hint_text(self.hint)
            .font(self.font)
            .frame(Frame::NONE)
            .margin(0)
            .desired_width(inner.width());
        let mut out = ui
            .scope_builder(
                UiBuilder::new()
                    .max_rect(inner)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| edit.show(ui),
            )
            .inner;
        if self.focus != Focus::Leave {
            out.response.request_focus();
        }
        if self.focus == Focus::TakeAndSelect {
            out.state
                .cursor
                .set_char_range(Some(text::CCursorRange::select_all(&out.galley)));
            out.state.store(ui.ctx(), out.response.id);
        }
        if out.response.has_focus() {
            surface::focus_ring(ui, area, self.radius);
        }
        let submitted = out.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        FieldResponse {
            changed: out.response.changed(),
            submitted,
            response: out.response.response,
        }
    }
}
