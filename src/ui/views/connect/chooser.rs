use super::*;

pub(super) fn chooser(ui: &mut Ui, area: Rect, on_page: bool, cx: &mut Cx) {
    let p = Palette::get(ui);
    let app = cx.app;
    let field_area = area.with_max_y(area.top() + if on_page { FIELD } else { metric::ROW + 4. });
    let typed = !cx.view.address.trim().is_empty();
    let go_width = if typed && on_page { 96. } else { 0. };
    let focus = std::mem::take(&mut cx.view.connect.focus);
    let field = Field::new(
        &mut cx.view.address,
        "Host, user@host or alias:~/folder",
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
    let rows = picker::with_places(&app.book, &app.hosts, devices, &raw);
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
                let category = std::mem::discriminant(&candidate.source);
                if group != Some(category) {
                    group = Some(category);
                    let title = take(ui, GROUP);
                    row::caption(
                        ui,
                        title,
                        match candidate.source {
                            Source::Saved(_) => "Folder pairs",
                            Source::Recent(_) => "Pick up where you left off",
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
                if cursor == Some(index)
                    && ui.input(|i| i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowUp))
                {
                    ui.scroll_to_rect(area, None);
                }
                if ui.is_rect_visible(area)
                    && place(ui, area, index, candidate, cursor == Some(index))
                {
                    clicked = Some(index);
                }
            }
            if !tailnet_shown {
                tailnet(ui, &take, cx);
            }
            #[cfg(windows)]
            crate::ui::views::wsl::show(ui, &take, cx);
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
        let place = cursor
            .and_then(|i| rows.get(i))
            .and_then(|row| match row.source {
                Source::Saved(i) => Some((app.book.pairs[i].clone(), true)),
                Source::Recent(i) => Some((app.book.recent[i].clone(), false)),
                _ => None,
            });
        if let Some((pair, link)) = place {
            cx.view.dialog = None;
            cx.emit(Action::OpenPair(pair, link));
            return;
        }
        match picker::resolve(&rows, cursor, &raw) {
            Some(target) => {
                cx.view.dialog = None;
                cx.emit(Action::Connect(target));
            }
            None => cx.view.connect.focus = Focus::Take,
        }
    }
}
