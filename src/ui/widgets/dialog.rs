//! One shape for every question the window asks: a title, what it is about,
//! and a footer whose buttons line up on the right.
use super::{
    button::{self, IconButton, Tone},
    rect, text,
};
use crate::ui::{
    icons::Icon,
    theme::{Palette, face, metric},
};
use eframe::egui::*;

pub struct Sheet<'a> {
    id: &'a str,
    title: &'a str,
    width: f32,
    close_button: bool,
}

impl<'a> Sheet<'a> {
    pub fn new(id: &'a str, title: &'a str) -> Self {
        Self {
            id,
            title,
            width: 340.,
            close_button: false,
        }
    }
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
    /// For sheets with no footer to leave by.
    pub fn close_button(mut self) -> Self {
        self.close_button = true;
        self
    }
    /// Shows the sheet. True when it was dismissed by its close button, Escape or a click outside.
    pub fn show(self, ctx: &Context, body: impl FnOnce(&mut Ui)) -> bool {
        let mut closed = false;
        let response = Modal::new(Id::unique(self.id))
            .frame(
                Frame::window(ctx.global_style().as_ref())
                    .inner_margin(16)
                    .corner_radius(12),
            )
            .backdrop_color(Color32::from_black_alpha(72))
            .show(ctx, |ui| {
                let p = Palette::get(ui);
                let wide = self.width.min(ctx.content_rect().width() - 64.);
                ui.set_width(wide);
                ui.spacing_mut().item_spacing.y = 0.;
                let (title, _) = ui.allocate_exact_size(vec2(wide, 22.), Sense::hover());
                let room = if self.close_button { 32. } else { 0. };
                text::clipped(
                    ui,
                    title.with_max_x(title.right() - room),
                    self.title,
                    face::heading(),
                    p.ink,
                );
                if self.close_button {
                    let slot = rect(
                        title.right() - 24.,
                        title.top() - 3.,
                        metric::CONTROL,
                        metric::CONTROL,
                    );
                    closed = IconButton::new(Icon::Close, "Close")
                        .show(ui, slot)
                        .clicked();
                }
                body(ui);
            });
        closed || response.should_close()
    }
}

/// A paragraph of quiet text across the sheet.
pub fn sentence(ui: &mut Ui, words: &str) {
    let ink = Palette::get(ui).ink_2;
    sentence_in(ui, words, ink);
}

pub fn sentence_in(ui: &mut Ui, words: &str, ink: Color32) {
    let width = ui.available_width();
    let at = ui.cursor().min;
    let height = text::paragraph(ui, at, width, words, face::regular(12.5), ink);
    ui.allocate_exact_size(vec2(width, height), Sense::hover());
}

/// The row of buttons that ends a sheet. Actions fill in from the right, most important first.
/// A way out that is not the answer can sit apart on the left.
pub struct Footer {
    bar: Rect,
    right: f32,
}

impl Footer {
    pub fn new(ui: &mut Ui) -> Self {
        ui.add_space(16.);
        let (bar, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), metric::ROW), Sense::hover());
        Self {
            bar,
            right: bar.right(),
        }
    }
    pub fn action(&mut self, ui: &Ui, label: &str, tone: Tone) -> bool {
        let wide = button::button_width(ui, label).max(76.);
        let area = rect(self.right - wide, self.bar.top(), wide, metric::ROW);
        self.right -= wide + 8.;
        button::button(ui, area, label, tone).clicked()
    }
    pub fn aside(&mut self, ui: &mut Ui, label: &str) -> bool {
        let wide = button::button_width(ui, label);
        let room = self.right - self.bar.left();
        let area = if room >= wide {
            rect(
                self.bar.left(),
                self.bar.top(),
                wide.max(76.).min(room),
                metric::ROW,
            )
        } else {
            // Reserve a second line rather than overlapping a destructive action.
            ui.add_space(8.);
            ui.allocate_exact_size(vec2(wide.max(76.), metric::ROW), Sense::hover())
                .0
        };
        button::button(ui, area, label, Tone::Quiet).clicked()
    }
}
