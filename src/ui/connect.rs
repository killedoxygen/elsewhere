use super::{App, style::*};
use eframe::egui::*;

impl App {
    pub(super) fn host_picker(&mut self, ui: &mut Ui, r: Rect) {
        let ui = &mut region(ui, r, "picker");
        let c = Colors::new(ui);
        let top = r.top() + self.view.heading_height();
        let center = pos2(r.center().x, (top + r.bottom()) / 2.);
        let start = if self.view.compact {
            r.left() + 10.
        } else {
            r.left() + 28.
        };
        let chip = rect(start, r.top() + 10., 102., 24.);
        if !self.view.compact {
            ui.painter()
                .rect_stroke(chip, 12, (1., c.raised_line), StrokeKind::Inside);
            icon(ui, chip.left_center() + vec2(15., 0.), ic::HOST, c.muted);
            text(
                ui,
                chip.left_center() + vec2(26., 0.),
                "Elsewhere",
                font(12.5),
                c.muted,
            );
        }
        if self.connecting() {
            icon_large(ui, center - vec2(0., 54.), ic::HOST, c.muted);
            ui.painter().text(
                center - vec2(0., 20.),
                Align2::CENTER_CENTER,
                "Connecting…",
                strong(14.),
                c.text,
            );
            let target = Rect::from_center_size(center, vec2(240., 22.));
            ui.painter().with_clip_rect(target).text(
                center,
                Align2::CENTER_CENTER,
                &self.target,
                font(13.),
                c.muted,
            );
            if pill(
                ui,
                Rect::from_center_size(center + vec2(0., 34.), vec2(88., 32.)),
                "Cancel",
                Tone::Quiet,
            )
            .clicked()
            {
                self.disconnect();
            }
            return;
        }
        let empty = self.hosts.is_empty();
        let bar = if empty {
            let at = center - vec2(0., 12.);
            icon_large(ui, at - vec2(0., 72.), ic::HOST, c.faint);
            ui.painter().text(
                at - vec2(0., 36.),
                Align2::CENTER_CENTER,
                "Connect to a host",
                strong(15.),
                c.text,
            );
            ui.painter().text(
                at + vec2(0., 34.),
                Align2::CENTER_CENTER,
                "Hosts from your SSH config will appear here.",
                font(12.5),
                c.faint,
            );
            Rect::from_center_size(at, vec2((r.width() - 40.).min(370.), 32.))
        } else {
            let x = if self.view.compact {
                start
            } else {
                chip.right() + 10.
            };
            rect(
                x,
                r.top() + (self.view.heading_height() - ROW) / 2.,
                r.right() - x - 10.,
                ROW,
            )
        };
        let mut input = bar;
        let mut submit = false;
        if empty {
            input.max.x -= 96.;
            submit = pill(
                ui,
                rect(input.right() + 8., input.top(), 88., input.height()),
                "Connect",
                Tone::Ink,
            )
            .clicked();
        } else {
            input.max.x -= 32.;
            let reload = self.view.address.trim().is_empty();
            if action(
                ui,
                rect(bar.right() - 28., bar.top(), 28., 28.),
                if reload { ic::REFRESH } else { ic::ARROW_RIGHT },
                if reload {
                    "Reload SSH hosts"
                } else {
                    "Connect"
                },
                true,
            )
            .clicked()
            {
                if reload {
                    self.reload_hosts();
                } else {
                    submit = true;
                }
            }
        }
        ui.painter()
            .rect(input, 7, c.raised, (1., c.raised_line), StrokeKind::Inside);
        let response = ui.place(
            Rect::from_min_max(input.min + vec2(9., 0.), input.max - vec2(8., 0.)),
            TextEdit::singleline(&mut self.view.address)
                .hint_text(if empty {
                    "user@host"
                } else {
                    "SSH alias or user@host"
                })
                .font(font(13.))
                .frame(Frame::NONE)
                .align(Align2::LEFT_CENTER),
        );
        focus_ring(ui, input, 7, response.has_focus());
        if response.changed() {
            self.view.connection_error = None;
        }
        let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let query = self.view.address.trim().to_lowercase();
        let filtered = self
            .hosts
            .iter()
            .filter(|h| {
                query.is_empty()
                    || h.alias.to_lowercase().contains(&query)
                    || h.detail().to_lowercase().contains(&query)
            })
            .collect::<Vec<_>>();
        let mut chosen = None;
        if !empty {
            let title = rect(r.left(), top, r.width(), COLS);
            boundary(ui, title);
            let address_x = r.left() + (r.width() * 0.43).round();
            let baseline = title.center().y;
            text(
                ui,
                pos2(title.left() + 14., baseline),
                "Host",
                font(12.),
                c.faint,
            );
            text(ui, pos2(address_x, baseline), "Address", font(12.), c.faint);
            let area = Rect::from_min_max(title.left_bottom() + vec2(0., 4.), r.max - vec2(0., 6.));
            let mut list = region(ui, area, "hosts");
            list.spacing_mut().item_spacing.y = 0.;
            ScrollArea::vertical().show_rows(&mut list, ROW, filtered.len(), |ui, range| {
                for i in range {
                    let host = filtered[i];
                    let (row, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
                    if resp.hovered() {
                        ui.painter()
                            .rect_filled(row.shrink2(vec2(6., 0.5)), 8, c.hover);
                    }
                    icon(ui, row.left_center() + vec2(22., 0.), ic::HOST, c.faint);
                    clipped(
                        ui,
                        rect(
                            row.left() + 38.,
                            row.top(),
                            address_x - row.left() - 60.,
                            ROW,
                        ),
                        &host.alias,
                        font(13.),
                        c.text,
                    );
                    clipped(
                        ui,
                        rect(address_x, row.top(), row.right() - address_x - 44., ROW),
                        &host.detail(),
                        font(12.5),
                        c.faint,
                    );
                    if resp.hovered() {
                        icon(
                            ui,
                            row.right_center() - vec2(24., 0.),
                            ic::ARROW_RIGHT,
                            c.muted,
                        );
                    }
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        chosen = Some(host.alias.clone());
                    }
                }
            });
            if filtered.is_empty() {
                ui.painter().text(
                    area.center(),
                    Align2::CENTER_CENTER,
                    "Press Enter to connect to this address.",
                    font(13.),
                    c.muted,
                );
            }
        }
        if submit || enter {
            if query.is_empty() {
                response.request_focus();
            } else {
                chosen = Some(self.view.address.clone());
            }
        }
        if let Some(target) = chosen {
            self.connect(target);
        }
    }
}
