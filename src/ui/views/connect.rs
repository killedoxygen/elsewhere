//! Before a connection there is no file manager, only the question of where to go.
//! The same field and list serve as a dialog once a host is connected.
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
use eframe::egui::*;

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
        &format!("Connecting to {}", cx.app.target),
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

fn chooser(ui: &mut Ui, area: Rect, on_page: bool, cx: &mut Cx) {
    let p = Palette::get(ui);
    let app = cx.app;
    let field_area = area.with_max_y(area.top() + if on_page { FIELD } else { metric::ROW + 4. });
    let typed = !cx.view.address.trim().is_empty();
    let go_width = if typed && on_page { 96. } else { 0. };
    let focus = std::mem::take(&mut cx.view.connect.focus);
    let field = Field::new(
        &mut cx.view.address,
        "Host, alias or user@host",
        if on_page {
            face::prompt()
        } else {
            face::body()
        },
    )
    .lead(Icon::Search)
    .radius(if on_page { 11 } else { metric::RADIUS })
    .trailing(go_width)
    .focus(focus)
    .salt("where")
    .show(ui, field_area);
    if field.changed {
        cx.view.connection_error = None;
        cx.view.connect.cursor = None;
    }
    let mut go = field.submitted;
    if go_width > 0. {
        let slot = Rect::from_min_max(
            pos2(
                field_area.right() - go_width + 4.,
                field_area.center().y - 14.,
            ),
            pos2(field_area.right() - 8., field_area.center().y + 14.),
        );
        go |= button::button(ui, slot, "Connect", Tone::Primary).clicked();
    }

    let mut top = field_area.bottom() + 4.;
    if let Some(error) = cx.view.connection_error.clone() {
        // What went wrong stays next to the thing you would change to fix it.
        let bar = rect(area.left(), top + 4., area.width(), metric::ROW);
        icons::paint(
            ui,
            bar.left_center() + vec2(18., 0.),
            Icon::Warning,
            p.danger,
        );
        let retry = rect(bar.right() - 96., bar.top(), 64., metric::ROW);
        let words = Rect::from_min_max(
            pos2(bar.left() + 36., bar.top()),
            pos2(retry.left() - 10., bar.bottom()),
        );
        text::clipped(ui, words, &error, face::body(), p.danger);
        ui.interact(words, ui.make_persistent_id("error"), Sense::hover())
            .on_hover_text(error);
        if button::button(ui, retry, "Retry", Tone::Quiet).clicked() {
            cx.emit(Action::Connect(cx.view.address.clone()));
            return;
        }
        let dismiss = rect(
            bar.right() - metric::CONTROL,
            bar.top(),
            metric::CONTROL,
            metric::ROW,
        );
        if IconButton::new(Icon::Close, "Dismiss")
            .show(ui, dismiss)
            .clicked()
        {
            cx.view.connection_error = None;
        }
        top = bar.bottom() + 2.;
    }

    let devices = match &app.devices {
        Devices::Ready(list) if cx.view.connect.tailnet => Some(list.as_slice()),
        _ => None,
    };
    let raw = cx.view.address.clone();
    let rows = picker::candidates(&app.hosts, devices, &raw);
    let reachable: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].online).collect();
    let mut cursor = cx
        .view
        .connect
        .cursor
        .filter(|i| reachable.contains(i))
        .or_else(|| picker::default_cursor(&rows, &raw));
    if field.response.has_focus() && !reachable.is_empty() {
        let (down, up) = ui.input(|i| (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp)));
        if down || up {
            let at = cursor.and_then(|c| reachable.iter().position(|&i| i == c));
            let next = match (at, down) {
                (None, true) => 0,
                (None, false) => reachable.len() - 1,
                (Some(i), true) => (i + 1).min(reachable.len() - 1),
                (Some(i), false) => i.saturating_sub(1),
            };
            cursor = Some(reachable[next]);
            cx.view.connect.cursor = cursor;
        }
    }

    let row_height = if on_page { ROW } else { metric::ROW };
    let mut clicked = None;
    let mut list = surface::region(
        ui,
        Rect::from_min_max(pos2(area.left(), top), area.max),
        "where",
    );
    list.spacing_mut().item_spacing.y = 0.;
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(&mut list, |ui| {
            let take = |ui: &mut Ui, h: f32| ui.allocate_space(vec2(ui.available_width(), h)).1;
            let mut group = None;
            let mut tailnet_shown = false;
            for (index, candidate) in rows.iter().enumerate() {
                if candidate.source == Source::Typed && !tailnet_shown {
                    tailnet(ui, &take, cx);
                    tailnet_shown = true;
                }
                if group != Some(candidate.source) {
                    group = Some(candidate.source);
                    let title = take(ui, GROUP);
                    row::caption(
                        ui,
                        title,
                        match candidate.source {
                            Source::Config => "From your SSH config",
                            Source::Tailnet => "On your tailnet",
                            Source::Typed => "Or connect to",
                        },
                    );
                    if candidate.source == Source::Tailnet {
                        tailnet_shown = true;
                        if row::caption_action(ui, title, "Look again").clicked() {
                            cx.emit(Action::LoadDevices);
                        }
                    }
                }
                let area = take(ui, row_height);
                if ui.is_rect_visible(area)
                    && place(ui, area, index, candidate, cursor == Some(index))
                {
                    clicked = Some(index);
                }
            }
            if !tailnet_shown {
                tailnet(ui, &take, cx);
            }
            if on_page && app.hosts.is_empty() && raw.trim().is_empty() {
                let at = take(ui, 80.);
                text::paragraph(
                    ui,
                    at.left_top() + vec2(8., 14.),
                    at.width() - 16.,
                    "Nothing in your SSH config yet, and that’s fine. Type an address above. \
                     Anything you add to ~/.ssh/config shows up here on its own.",
                    face::regular(12.5),
                    p.ink_3,
                );
            }
        });

    if let Some(index) = clicked {
        cursor = Some(index);
        go = true;
    }
    if go {
        match picker::resolve(&rows, cursor, &raw) {
            Some(target) => {
                cx.view.dialog = None;
                cx.emit(Action::Connect(target));
            }
            None => cx.view.connect.focus = Focus::Take,
        }
    }
}

/// The tailnet group before it has rows: an invitation, a wait, or what went wrong.
/// Nothing is read from Tailscale until the user asks.
fn tailnet(ui: &mut Ui, take: &dyn Fn(&mut Ui, f32) -> Rect, cx: &mut Cx) {
    let p = Palette::get(ui);
    let title = take(ui, GROUP);
    row::caption(ui, title, "On your tailnet");
    let say = |ui: &mut Ui, words: &str| {
        let line = take(ui, metric::ROW);
        text::clipped(
            ui,
            line.shrink2(vec2(8., 0.)),
            words,
            face::regular(12.5),
            p.ink_3,
        );
    };
    if !cx.view.connect.tailnet {
        if row::caption_action(ui, title, "Show devices").clicked() {
            cx.emit(Action::LoadDevices);
        }
        return;
    }
    match &cx.app.devices {
        Devices::Idle | Devices::Loading => {
            text::label(
                ui,
                title.right_bottom() + vec2(-8., -7.),
                Align2::RIGHT_BOTTOM,
                "Looking…",
                face::caption(),
                p.accent,
            );
        }
        Devices::Failed(error) => {
            if row::caption_action(ui, title, "Try again").clicked() {
                cx.emit(Action::LoadDevices);
            }
            say(ui, error);
        }
        Devices::Ready(list) => {
            if row::caption_action(ui, title, "Look again").clicked() {
                cx.emit(Action::LoadDevices);
            }
            say(
                ui,
                if list.is_empty() {
                    "No other devices on this tailnet."
                } else {
                    "No matching devices."
                },
            );
        }
    }
}

/// One place you could go. True when it was clicked.
fn place(ui: &mut Ui, area: Rect, index: usize, candidate: &Candidate, hot: bool) -> bool {
    let p = Palette::get(ui);
    let response = ui.interact(
        area,
        ui.make_persistent_id(("place", index)),
        if candidate.online {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let lit = candidate.online && (hot || response.hovered());
    if lit {
        row::fill(ui, area, row::Fill::Hover, false);
    }
    icons::paint(
        ui,
        area.left_center() + vec2(18., 0.),
        if candidate.source == Source::Typed {
            Icon::Plus
        } else {
            Icon::Host
        },
        if candidate.online { p.ink_2 } else { p.ink_4 },
    );
    let mut right = area.right() - 10.;
    let meta = if !candidate.online {
        "Offline"
    } else if hot {
        "Connect  ↵"
    } else {
        ""
    };
    if !meta.is_empty() {
        let label = text::label(
            ui,
            pos2(right, area.center().y),
            Align2::RIGHT_CENTER,
            meta,
            face::detail(),
            if hot { p.ink } else { p.ink_3 },
        );
        right = label.left() - 12.;
    }
    let split = (area.left() + 36. + 136.).min(right);
    text::clipped(
        ui,
        Rect::from_min_max(
            pos2(area.left() + 36., area.top()),
            pos2(split - 8., area.bottom()),
        ),
        &candidate.name,
        if hot {
            face::body_strong()
        } else {
            face::body()
        },
        if candidate.online { p.ink } else { p.ink_3 },
    );
    text::clipped(
        ui,
        Rect::from_min_max(pos2(split, area.top()), pos2(right, area.bottom())),
        &candidate.address,
        face::body(),
        p.ink_3,
    );
    candidate.online && response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
