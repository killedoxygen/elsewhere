//! A quick look at one file without opening it anywhere.
use crate::{
    app::Preview,
    files::Kind,
    pane::Side,
    transfer::Node,
    ui::{
        actions::{Action, Cx},
        icons::{self, Icon},
        model::paths,
        theme::{Palette, face, metric},
        widgets::{
            button::{self, IconButton, Tone},
            progress, rect,
            stop::{self, Stop},
            text,
        },
    },
};
use eframe::egui::*;

pub fn show(ctx: &Context, cx: &mut Cx, side: Side, index: usize, file: &Node) {
    let mut close = ctx.input(|i| i.key_pressed(Key::Space));
    let mut step = ctx.input(|i| {
        if i.key_pressed(Key::ArrowUp) || i.key_pressed(Key::ArrowLeft) {
            -1
        } else if i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowRight) {
            1
        } else {
            0
        }
    });
    let count = cx.app.pane(side).visible.len();
    // Something to look at gets room. A file with nothing to show gets a small sheet, not an empty hall.
    let window = ctx.content_rect().size();
    let shows = matches!(cx.app.preview, Preview::Text(..) | Preview::Picture(_));
    let width = f32::min(if shows { 800. } else { 420. }, window.x - 60.);
    // As tall as what it shows, up to what the window allows.
    let height = match &cx.app.preview {
        Preview::Text(words, _) => 26. + words.lines().take(32).count() as f32 * 19.,
        Preview::Picture(texture) => texture.resolution_vec2().y + 20.,
        _ => 48.,
    }
    .clamp(48., (window.y - 180.).clamp(96., 530.));
    let response = Modal::new(Id::unique("preview"))
        .frame(
            Frame::window(ctx.global_style().as_ref())
                .inner_margin(16)
                .corner_radius(12),
        )
        .backdrop_color(Color32::from_black_alpha(72))
        .show(ctx, |ui| {
            let p = Palette::get(ui);
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.;
            let (bar, _) = ui.allocate_exact_size(vec2(width, metric::CONTROL), Sense::hover());
            icons::paint_object(
                ui,
                bar.left_center() + vec2(10., 0.),
                Icon::for_entry(file.name(), Kind::File),
                1.,
            );
            text::clipped(
                ui,
                Rect::from_min_max(
                    bar.left_top() + vec2(28., 0.),
                    bar.right_bottom() - vec2(96., 0.),
                ),
                file.name(),
                face::heading(),
                p.ink,
            );
            for (slot, icon, label, enabled, direction) in [
                (3., Icon::Back, "Previous", index > 0, -1),
                (2., Icon::Forward, "Next", index + 1 < count, 1),
                (1., Icon::Close, "Close", true, 0),
            ] {
                let area = rect(
                    bar.right() - slot * metric::CONTROL,
                    bar.top(),
                    metric::CONTROL,
                    metric::CONTROL,
                );
                if IconButton::new(icon, label)
                    .enabled(enabled)
                    .show(ui, area)
                    .clicked()
                {
                    if direction == 0 {
                        close = true;
                    } else {
                        step = direction;
                    }
                }
            }
            ui.add_space(10.);
            let (body, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            match &cx.app.preview {
                Preview::Text(words, more) => {
                    ui.painter().rect_filled(body, metric::RADIUS, p.hover);
                    let mut page = ui.new_child(UiBuilder::new().max_rect(body.shrink(10.)));
                    ScrollArea::both()
                        .id_salt(file)
                        .auto_shrink([false, false])
                        .show(&mut page, |ui| {
                            ui.add(
                                Label::new(RichText::new(words).font(face::body()).color(p.ink))
                                    .selectable(true)
                                    .wrap_mode(TextWrapMode::Extend),
                            );
                            if *more {
                                ui.add_space(8.);
                                ui.label(
                                    RichText::new("Showing the first 256 KB.")
                                        .font(face::detail())
                                        .color(p.ink_3),
                                );
                            }
                        });
                }
                Preview::Picture(texture) => {
                    ui.painter().rect_filled(body, metric::RADIUS, p.hover);
                    let native = texture.resolution_vec2();
                    let fit = body.shrink(10.);
                    let scale = (fit.width() / native.x)
                        .min(fit.height() / native.y)
                        .min(1.);
                    ui.painter().image(
                        texture.id(),
                        Rect::from_center_size(body.center(), native * scale),
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        Color32::WHITE,
                    );
                }
                Preview::Details(words) => {
                    text::paragraph(
                        ui,
                        body.left_top(),
                        width,
                        words,
                        face::regular(12.5),
                        p.ink_2,
                    );
                }
                _ => {
                    text::label(
                        ui,
                        body.left_top() + vec2(0., 8.),
                        Align2::LEFT_CENTER,
                        "Reading…",
                        face::regular(12.5),
                        p.ink_2,
                    );
                    progress::meter(ui, rect(body.left(), body.top() + 26., 180., 3.), None);
                }
            }
            ui.add_space(10.);
            let (foot, _) = ui.allocate_exact_size(vec2(width, metric::ROW), Sense::hover());
            let editable = matches!(cx.app.preview, Preview::Text(..));
            let place = paths::of(cx.app, &file.parent());
            stop::paint(
                ui,
                foot.with_max_x(foot.right() - if editable { 96. } else { 0. }),
                &Stop {
                    host: place.host.as_deref(),
                    path: &place.path,
                },
                false,
            );
            if editable
                && button::button(
                    ui,
                    rect(foot.right() - 84., foot.top(), 84., metric::ROW),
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
    } else if step != 0
        && let Some(next) = index.checked_add_signed(step)
        && next < count
    {
        cx.emit(Action::Preview(side, next));
    }
}
