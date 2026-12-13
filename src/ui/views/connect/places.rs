use super::*;

/// The tailnet group before it has rows: an invitation, a wait, or what went wrong.
/// Nothing is read from Tailscale until the user asks.
pub(super) fn tailnet(ui: &mut Ui, take: &dyn Fn(&mut Ui, f32) -> Rect, cx: &mut Cx) {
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
pub(super) fn place(
    ui: &mut Ui,
    area: Rect,
    index: usize,
    candidate: &Candidate,
    hot: bool,
) -> bool {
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
    let lead = area.left_center() + vec2(18., 0.);
    let ink = if candidate.online { p.ink_2 } else { p.ink_4 };
    match candidate.source {
        // A place you were is a folder, so it looks like one.
        Source::Recent(_) => icons::paint_object(ui, lead, Icon::FolderObject, 1.),
        Source::Saved(_) => icons::paint(ui, lead, Icon::Bookmark, ink),
        Source::Typed => icons::paint(ui, lead, Icon::Plus, ink),
        _ => icons::paint(ui, lead, Icon::Host, ink),
    }
    let mut right = area.right() - 10.;
    let meta = if !candidate.online {
        "Offline"
    } else if hot {
        if matches!(candidate.source, Source::Recent(_) | Source::Saved(_)) {
            "Open  ↵"
        } else {
            "Connect  ↵"
        }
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
    let response = response.on_hover_text(format!("{}\n{}", candidate.name, candidate.address));
    candidate.online && response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
