use crate::{
    app::Preview,
    pane::Side,
    transfer::Node,
    ui::{
        actions::{Action, Cx},
        icons::Icon,
        theme::{Palette, face},
        widgets::{
            button::{self, IconButton, Tone},
            rect, text,
        },
    },
};
use eframe::egui::*;

pub fn show(ctx: &Context, cx: &mut Cx, side: Side, index: usize, file: &Node) {
    let mut close = ctx.input(|i| i.key_pressed(Key::Space));
    let mut delta = ctx.input(|i| {
        if i.key_pressed(Key::ArrowUp) || i.key_pressed(Key::ArrowLeft) {
            -1
        } else if i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowRight) {
            1
        } else {
            0
        }
    });
    let count = cx.app.pane(side).visible.len();
    let response = Modal::new(Id::unique("preview"))
        .frame(
            Frame::window(ctx.global_style().as_ref())
                .inner_margin(14)
                .corner_radius(12),
        )
        .show(ctx, |ui| {
            let p = Palette::get(ui);
            let size = ctx.content_rect().size() - vec2(60., 80.);
            let width = size.x.min(800.);
            ui.set_width(width);
            let (bar, _) = ui.allocate_exact_size(vec2(width, 28.), Sense::hover());
            text::clipped(
                ui,
                bar.with_max_x(bar.right() - 95.),
                file.name(),
                face::heading(),
                p.ink,
            );
            for (x, glyph, label, valid, direction) in [
                (86., Icon::Back, "Previous", index > 0, -1),
                (58., Icon::Forward, "Next", index + 1 < count, 1),
                (28., Icon::Close, "Close", true, 0),
            ] {
                if IconButton::new(glyph, label)
                    .enabled(valid)
                    .show(ui, rect(bar.right() - x, bar.top(), 28., 28.))
                    .clicked()
                {
                    if direction == 0 {
                        close = true;
                    } else {
                        delta = direction;
                    }
                }
            }
            let ideal = match &cx.app.preview {
                Preview::Text(words, _) => 26. + words.lines().take(32).count() as f32 * 19.,
                Preview::Picture(texture) => texture.resolution_vec2().y,
                _ => 96.,
            };
            let height = ideal.max(96.).min((size.y - 100.).clamp(96., 530.));
            ui.add_space(6.);
            ui.allocate_ui(vec2(width, height), |ui| {
                ui.set_height(height);
                match &cx.app.preview {
                    Preview::Text(words, more) => {
                        ScrollArea::both()
                            .id_salt(file)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.add(
                                    Label::new(RichText::new(words).font(face::body()))
                                        .selectable(true)
                                        .wrap_mode(TextWrapMode::Extend),
                                );
                                if *more {
                                    ui.label("Showing the first 256 KB.");
                                }
                            });
                    }
                    Preview::Picture(texture) => {
                        let r = ui.max_rect();
                        let native = texture.resolution_vec2();
                        let scale = (r.width() / native.x).min(r.height() / native.y).min(1.);
                        ui.painter().image(
                            texture.id(),
                            Rect::from_center_size(r.center(), native * scale),
                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                            Color32::WHITE,
                        );
                    }
                    Preview::Details(info) => {
                        ui.centered_and_justified(|ui| ui.label(info));
                    }
                    _ => {
                        ui.centered_and_justified(|ui| ui.spinner());
                    }
                }
            });
            ui.add_space(8.);
            let (bottom, _) = ui.allocate_exact_size(vec2(width, 28.), Sense::hover());
            text::clipped(
                ui,
                bottom.with_max_x(bottom.right() - 108.),
                &file.label(),
                face::caption(),
                p.ink_3,
            );
            if matches!(cx.app.preview, Preview::Text(..))
                && button::button(
                    ui,
                    rect(bottom.right() - 100., bottom.top(), 100., 28.),
                    "Edit…",
                    Tone::Quiet,
                )
                .clicked()
            {
                cx.emit(Action::EditFile(file.clone()));
                close = true;
            }
        });
    if close || response.should_close() {
        cx.view.dialog = None;
        cx.emit(Action::ClosePreview);
    } else if delta != 0
        && let Some(next) = index.checked_add_signed(delta)
        && next < count
    {
        cx.emit(Action::Preview(side, next));
    }
}
