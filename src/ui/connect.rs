use super::{App, Dialog, style::*};
use crate::{
    hosts::{Destination, Host},
    pane::Side,
    tailscale::Devices,
};
use eframe::egui::*;
use std::borrow::Cow;
use std::time::Duration;

#[derive(Default)]
pub(super) struct Picker {
    pub(super) tailnet: bool,
    focus: bool,
    cursor: Option<usize>,
}

impl Picker {
    pub(super) fn reset_query(&mut self) {
        self.cursor = None;
        self.focus = false;
    }

    fn sources(&mut self, ui: &Ui, track: Rect) -> bool {
        let c = Colors::new(ui);
        ui.painter().rect_filled(track, 8, c.recess);
        let ssh = rect(track.left() + 2., track.top() + 2., 46., 24.);
        let devices = rect(ssh.right() + 2., ssh.top(), 74., 24.);
        let t = ui
            .ctx()
            .animate_bool_responsive(ui.make_persistent_id("source"), self.tailnet);
        raised(
            ui,
            Rect::from_min_max(ssh.min.lerp(devices.min, t), ssh.max.lerp(devices.max, t)),
            6,
        );
        let current = self.tailnet;
        for (r, label, tailnet) in [(ssh, "SSH", false), (devices, "Tailscale", true)] {
            let hit = ui
                .interact(r, ui.make_persistent_id(label), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let selected = self.tailnet == tailnet;
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                if selected { strong(12.) } else { font(12.) },
                if selected || hit.hovered() {
                    c.text
                } else {
                    c.muted
                },
            );
            if hit.clicked() && !selected {
                self.tailnet = tailnet;
                self.cursor = None;
                self.focus = true;
                ui.ctx().request_repaint();
            }
        }
        current != self.tailnet
    }
}

struct Candidate<'a> {
    name: &'a str,
    address: Cow<'a, str>,
    destination: &'a str,
    online: bool,
}

fn candidates<'a>(
    tailnet: bool,
    hosts: &'a [Host],
    devices: &'a Devices,
    query: &str,
) -> Vec<Candidate<'a>> {
    let query = query.to_lowercase();
    let matches = |s: &str| query.is_empty() || s.to_lowercase().contains(&query);
    if tailnet {
        let Devices::Ready(list) = devices else {
            return Vec::new();
        };
        list.iter()
            .filter(|d| matches(&d.name) || matches(&d.address) || matches(&d.dns))
            .map(|d| Candidate {
                name: &d.name,
                address: Cow::Borrowed(&d.address),
                destination: &d.address,
                online: d.online,
            })
            .collect()
    } else {
        hosts
            .iter()
            .filter_map(|h| {
                let detail = h.detail();
                (matches(&h.alias) || matches(&detail)).then_some(Candidate {
                    name: &h.alias,
                    address: Cow::Owned(detail),
                    destination: &h.alias,
                    online: true,
                })
            })
            .collect()
    }
}

// Plain Enter honors the typed SSH destination. On Tailscale, it only
// resolves an unambiguous device, never an arbitrary name through DNS.
fn resolve(
    rows: &[Candidate<'_>],
    cursor: Option<usize>,
    raw: &str,
    tailnet: bool,
) -> Option<String> {
    let (prefix, query) = query_parts(raw);
    let pick = match cursor {
        Some(i) => rows.get(i)?,
        None if !tailnet => return (!raw.trim().is_empty()).then(|| raw.trim().to_owned()),
        None if query.is_empty() => return None,
        None if rows.len() == 1 => &rows[0],
        None => {
            let mut exact = rows
                .iter()
                .filter(|r| r.name.eq_ignore_ascii_case(query) || r.destination == query);
            let first = exact.next()?;
            if exact.next().is_some() {
                return None;
            }
            first
        }
    };
    pick.online.then(|| format!("{prefix}{}", pick.destination))
}

fn query_parts(value: &str) -> (&str, &str) {
    let value = value.trim();
    value
        .rfind('@')
        .map_or(("", value), |at| value.split_at(at + 1))
}

impl Picker {
    fn rows(
        &mut self,
        ui: &mut Ui,
        field: &Response,
        rows: &[Candidate<'_>],
        area: Rect,
        address_x: f32,
    ) -> Option<usize> {
        let c = Colors::new(ui);
        let available = rows.iter().take_while(|r| r.online).count();
        let cursor = &mut self.cursor;
        if cursor.is_some_and(|i| i >= available) {
            *cursor = None;
        }
        let mut scroll = ScrollArea::vertical().id_salt(self.tailnet);
        if field.changed() {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        if field.has_focus() && available > 0 {
            let (down, up) =
                ui.input(|i| (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp)));
            if down || up {
                let idx = if down {
                    cursor.map_or(0, |i| (i + 1).min(available - 1))
                } else {
                    cursor.map_or(available - 1, |i| i.saturating_sub(1))
                };
                *cursor = Some(idx);
                scroll =
                    scroll.vertical_scroll_offset((idx as f32 * ROW - area.height() / 2.).max(0.));
            }
        }
        let mut list = region(ui, area, "hosts");
        list.spacing_mut().item_spacing.y = 0.;
        let mut clicked = None;
        scroll.show_rows(&mut list, ROW, rows.len(), |ui, range| {
            for i in range {
                let host = &rows[i];
                let (row, resp) = ui.allocate_exact_size(
                    vec2(ui.available_width(), ROW),
                    if host.online {
                        Sense::click()
                    } else {
                        Sense::hover()
                    },
                );
                if *cursor == Some(i) || (resp.hovered() && host.online) {
                    ui.painter().rect_filled(
                        row.shrink2(vec2(6., 0.)),
                        6,
                        if *cursor == Some(i) {
                            c.selected
                        } else {
                            c.hover
                        },
                    );
                }
                icon(ui, row.left_center() + vec2(22., 0.), ic::HOST, c.faint);
                clipped(
                    ui,
                    rect(
                        row.left() + 40.,
                        row.top(),
                        address_x - row.left() - 48.,
                        ROW,
                    ),
                    host.name,
                    font(13.),
                    if host.online { c.text } else { c.faint },
                );
                clipped(
                    ui,
                    rect(
                        address_x,
                        row.top(),
                        row.right() - address_x - if host.online { 40. } else { 66. },
                        ROW,
                    ),
                    &host.address,
                    font(12.5),
                    c.faint,
                );
                if !host.online {
                    ui.painter().text(
                        row.right_center() - vec2(14., 0.),
                        Align2::RIGHT_CENTER,
                        "Offline",
                        font(12.),
                        c.faint,
                    );
                } else {
                    if resp.hovered() {
                        icon(
                            ui,
                            row.right_center() - vec2(22., 0.),
                            ic::ARROW_RIGHT,
                            c.muted,
                        );
                    }
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        clicked = Some(i);
                    }
                }
            }
        });
        clicked
    }
}

impl super::View {
    // The local pane remains usable while a connection needs attention.
    // Retry returns early so we do not process a stale host click this frame.
    fn picker_body(&mut self, ui: &Ui, title: Rect, r: Rect) -> Option<Rect> {
        let c = Colors::new(ui);
        let mut area = Rect::from_min_max(title.left_bottom() + vec2(0., 4.), r.max - vec2(0., 6.));

        if let Some(error) = &self.connection_error {
            let bar = area.with_max_y(area.top() + ROW).shrink2(vec2(6., 0.));
            icon(ui, bar.left_center() + vec2(16., 0.), ic::WARNING, c.red);
            let words = rect(bar.left() + 32., bar.top(), bar.width() - 128., ROW);
            clipped(ui, words, error, font(12.5), c.red);
            ui.interact(words, ui.make_persistent_id("error"), Sense::hover())
                .on_hover_text(error);
            if pill(
                ui,
                rect(bar.right() - 90., bar.top(), 60., ROW),
                "Retry",
                Tone::Quiet,
            )
            .clicked()
            {
                return None;
            }
            if action(
                ui,
                rect(bar.right() - ROW, bar.top(), ROW, ROW),
                ic::CLOSE,
                "Dismiss error",
                true,
            )
            .clicked()
            {
                self.connection_error = None;
            }
            area.min.y += ROW + 4.;
        } else if !matches!(self.dialog, Some(Dialog::Connect))
            && !self.preferences.welcomed
            && !self.picker.tailnet
        {
            let tips = area.with_min_y(area.bottom() - 54.).shrink2(vec2(8., 0.));
            ui.painter().rect_filled(tips, 7, c.recess);
            let at = tips.left_top() + vec2(12., 17.);
            text(
                ui,
                at,
                "Choose a host or enter user@host.",
                strong(12.),
                c.text,
            );
            text(
                ui,
                at + vec2(0., 19.),
                "Drag files across or use the arrow.",
                font(12.),
                c.muted,
            );
            if action(
                ui,
                Rect::from_center_size(tips.right_center() - vec2(18., 0.), Vec2::splat(ROW)),
                ic::CLOSE,
                "Dismiss tips",
                true,
            )
            .clicked()
            {
                self.preferences.welcome_done();
            }
            area.max.y -= 58.;
        }

        Some(area)
    }
}

impl App {
    pub(super) fn open_connect(&mut self) {
        if self.connecting() {
            return;
        }
        self.reload_hosts();
        if self.connection.is_some() {
            self.view.address.clear();
        }
        self.view.picker.focus = true;
        self.view.picker.cursor = None;
        if self.view.picker.tailnet {
            self.reload_devices();
        }
        if self.connection.is_some() {
            self.dialog(Dialog::Connect, String::new());
        } else {
            self.active = Side::Remote;
        }
    }

    pub(super) fn cancel_connect(&mut self) {
        let previous = self.target.clone();
        if self.disconnect() {
            self.active = Side::Remote;
            self.view.address = previous;
            self.view.picker.focus = true;
        }
    }

    fn connecting_view(&mut self, ui: &Ui, r: Rect) {
        let c = Colors::new(ui);
        let center = r.center();
        ui.painter().text(
            center - vec2(0., 35.),
            Align2::CENTER_CENTER,
            "Connecting…",
            strong(14.),
            c.text,
        );
        let target = Rect::from_center_size(center - vec2(0., 13.), vec2(r.width() - 40., 20.));
        ui.painter().with_clip_rect(target).text(
            target.center(),
            Align2::CENTER_CENTER,
            &self.target,
            font(13.),
            c.muted,
        );
        let track = Rect::from_center_size(center + vec2(0., 8.), vec2(124., 3.));
        ui.painter().rect_filled(track, 2, c.track);
        let t = if self.view.preferences.reduce_motion {
            0.5
        } else {
            ui.ctx().request_repaint_after(Duration::from_millis(32));
            let age = self
                .view
                .connect_started
                .map_or(0., |t| t.elapsed().as_secs_f32());
            (1. - (age * 4.).cos()) * 0.5
        };
        ui.painter().rect_filled(
            rect(track.left() + 88. * t, track.top(), 36., 3.),
            2,
            c.send,
        );
        if pill(
            ui,
            Rect::from_center_size(center + vec2(0., 40.), vec2(84., ROW)),
            "Cancel",
            Tone::Quiet,
        )
        .clicked()
        {
            self.cancel_connect();
        }
    }

    pub(super) fn host_picker(&mut self, ui: &mut Ui, r: Rect) {
        let ui = &mut region(ui, r, "picker");
        let c = Colors::new(ui);
        if self.connecting() {
            self.connecting_view(ui, r);
            return;
        }
        let dialog = matches!(self.view.dialog, Some(Dialog::Connect));
        let height = self.view.heading_height();
        let left = if dialog || self.view.compact { 8. } else { 28. };
        let track = rect(r.left() + left, r.top() + (height - ROW) / 2., 126., ROW);
        if self.view.picker.sources(ui, track) {
            self.view.address.clear();
            self.view.connection_error = None;
            if self.view.picker.tailnet {
                self.reload_devices();
            } else {
                self.reload_hosts();
            }
        }
        let tailnet = self.view.picker.tailnet;
        let x = track.right() + 8.;
        let input = rect(x, track.top(), r.right() - x - 42., ROW);
        ui.painter()
            .rect(input, 7, c.raised, (1., c.raised_line), StrokeKind::Inside);
        let hint = if tailnet {
            "Device or user@device"
        } else {
            "SSH alias or user@host"
        };
        let field = TextEdit::singleline(&mut self.view.address)
            .hint_text(if input.width() < 158. {
                if tailnet { "Device" } else { "user@host" }
            } else {
                hint
            })
            .font(font(13.))
            .frame(Frame::NONE)
            .align(Align2::LEFT_CENTER)
            .desired_width(input.width() - 16.);
        let mut out = ui
            .scope_builder(
                UiBuilder::new()
                    .max_rect(input.shrink2(vec2(8., 0.)))
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| field.show(ui),
            )
            .inner;
        if self.view.picker.focus {
            out.response.request_focus();
            out.state
                .cursor
                .set_char_range(Some(text::CCursorRange::select_all(&out.galley)));
            out.state.store(ui.ctx(), out.response.id);
            self.view.picker.focus = false;
        }
        if out.response.has_focus() && !dialog {
            self.active = Side::Remote;
        }
        focus_ring(ui, input, 7, out.response.has_focus());
        if out.response.changed() {
            self.view.connection_error = None;
            self.view.picker.cursor = None;
        }
        let enter = out.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let reload = self.view.address.trim().is_empty() && self.view.picker.cursor.is_none();
        let label = if !reload {
            "Connect"
        } else if tailnet {
            "Refresh devices"
        } else {
            "Reload SSH hosts"
        };
        let button = action(
            ui,
            rect(r.right() - 36., track.top(), ROW, ROW),
            if reload { ic::REFRESH } else { ic::ARROW_RIGHT },
            label,
            true,
        )
        .clicked();
        if reload && button {
            if tailnet {
                self.reload_devices();
            } else {
                self.reload_hosts();
            }
            return;
        }

        let title = rect(r.left(), r.top() + height, r.width(), COLS);
        boundary(ui, title);
        let address_x = r.left() + (r.width() * 0.43).round();
        text(
            ui,
            title.left_center() + vec2(14., 0.),
            if tailnet { "Device" } else { "Host" },
            font(12.),
            c.faint,
        );
        text(
            ui,
            pos2(address_x, title.center().y),
            "Address",
            font(12.),
            c.faint,
        );
        let Some(area) = self.view.picker_body(ui, title, r) else {
            self.connect(self.target.clone());
            return;
        };

        let raw = self.view.address.trim();
        let (_, query) = query_parts(raw);
        let rows = candidates(tailnet, &self.hosts, &self.devices, query);
        if rows.is_empty() && self.view.connection_error.is_none() {
            let message = if tailnet {
                match &self.devices {
                    Devices::Loading | Devices::Idle => "Loading Tailscale devices…",
                    Devices::Failed(error) => error,
                    Devices::Ready(list) if list.is_empty() => "No other devices on this tailnet.",
                    _ => "No matching devices.",
                }
            } else if raw.is_empty() {
                "Hosts from your SSH config will appear here."
            } else {
                "Press Enter to connect to this address."
            };
            ui.painter().text(
                area.center(),
                Align2::CENTER_CENTER,
                message,
                font(12.5),
                c.muted,
            );
        }

        let clicked = self
            .view
            .picker
            .rows(ui, &out.response, &rows, area, address_x);
        if clicked.is_some() || enter || (button && !reload) {
            if let Some(target) = resolve(&rows, clicked.or(self.view.picker.cursor), raw, tailnet)
            {
                if let Err(error) = Destination::parse(&target) {
                    self.notice(error.to_string());
                    return;
                }
                self.view.dialog = None;
                self.connect(target);
            } else {
                out.response.request_focus();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tailscale::Device;

    #[test]
    fn duplicate_device_labels_require_an_explicit_choice() {
        let rows = ["100.64.1.1", "100.64.1.2"].map(|ip| Candidate {
            name: "work",
            address: Cow::Borrowed(ip),
            destination: ip,
            online: true,
        });
        assert_eq!(resolve(&rows, None, "work", true), None);
        assert_eq!(
            resolve(&rows, Some(1), "work", true).as_deref(),
            Some("100.64.1.2")
        );
    }

    #[test]
    fn device_selection_preserves_the_typed_login_and_skips_offline_hosts() {
        let devices = Devices::Ready(vec![
            Device {
                name: "studio".into(),
                dns: "studio.example.ts.net".into(),
                address: "100.64.1.1".into(),
                online: true,
            },
            Device {
                name: "studio-2".into(),
                dns: "studio-2.example.ts.net".into(),
                address: "100.64.1.2".into(),
                online: false,
            },
        ]);
        let rows = candidates(true, &[], &devices, "st");
        assert_eq!(resolve(&rows, None, "alex@st", true), None);
        assert_eq!(
            resolve(&rows, Some(0), "alex@st", true).as_deref(),
            Some("alex@100.64.1.1")
        );
        assert_eq!(resolve(&rows, Some(1), "alex@st", true), None);
        assert_eq!(
            resolve(&rows, None, "studio", true).as_deref(),
            Some("100.64.1.1")
        );
        assert_eq!(resolve(&[], None, "studio", true), None);
        assert_eq!(
            resolve(&[], None, "demo@host:2222", false).as_deref(),
            Some("demo@host:2222")
        );
    }
}
