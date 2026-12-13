mod address;
pub(in crate::ui) mod form;
mod welcome;

use super::*;
use crate::tailscale::Devices;
use picker::{Candidate, Source};

const GROUP: f32 = 34.;

fn heading(source: Source) -> &'static str {
    match source {
        Source::Site => "Saved sites",
        Source::Saved(_) => "Folder pairs",
        Source::Recent(_) => "Recent folders",
        Source::Config => "SSH config",
        Source::Tailnet => "Tailscale",
        Source::Typed => "Direct connection",
    }
}

impl Desktop {
    pub(super) fn candidates(&self) -> Vec<Candidate> {
        let devices = match &self.app.devices {
            Devices::Ready(list) if self.app.view.connect.tailnet => Some(list.as_slice()),
            _ => None,
        };
        let mut rows = picker::with_places(
            &self.app.book,
            &self.app.hosts,
            devices,
            &self.app.view.address,
        );
        if let Some(typed) = rows.iter_mut().find(|r| r.source == Source::Typed)
            && let Ok(request) = crate::destination::Request::parse(&typed.destination)
        {
            let transport = crate::remote::Transport::choose(
                &request.host,
                self.app.view.preferences.system_ssh,
                &self.app.hosts,
            );
            typed.name = paths::host_label(&self.app.book, &request.host);
            typed.address = transport.label().into();
            if let Some(path) = request.path {
                typed.address.push_str("     ");
                typed.address.push_str(&path);
            }
        } else {
            // Partial URLs are editable, but must not be selectable results.
            rows.retain(|row| row.source != Source::Typed);
        }
        rows
    }
    fn cursor(&self, rows: &[Candidate]) -> Option<usize> {
        self.app
            .view
            .connect
            .cursor
            .filter(|&i| rows.get(i).is_some_and(|r| r.online))
            .or_else(|| picker::default_cursor(rows, &self.app.view.address))
    }
    pub(super) fn choose(&mut self, down: bool) {
        let rows = self.candidates();
        let at = self.cursor(&rows);
        let mut indices = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.online)
            .map(|(i, _)| i);
        self.app.view.connect.cursor = if down {
            indices.find(|&i| at.is_none_or(|a| i > a))
        } else {
            indices.rfind(|&i| at.is_none_or(|a| i < a))
        }
        .or(at);
    }

    pub(super) fn go(&mut self, clicked: Option<usize>, new_window: bool) {
        let rows = self.candidates();
        let at = clicked.or_else(|| self.cursor(&rows));
        let pair = at.and_then(|i| rows.get(i)).and_then(|r| match r.source {
            Source::Recent(i) => Some((self.app.book.recent[i].clone(), false)),
            Source::Saved(i) => Some((self.app.book.pairs[i].clone(), true)),
            _ => None,
        });
        let Some(address) = picker::resolve(&rows, at, &self.app.view.address) else {
            return;
        };
        if pair.is_none()
            && let Err(error) = crate::destination::Request::parse(&address)
        {
            self.app.view.connection_error = Some(error.to_string());
            return;
        }
        if new_window {
            let (local, remote) = if let Some((pair, _)) = pair {
                (pair.local.clone(), pair.label())
            } else {
                (self.app.local.path.label().into(), address)
            };
            match std::env::current_exe().and_then(|exe| {
                std::process::Command::new(exe)
                    .arg(local)
                    .arg(remote)
                    .spawn()
            }) {
                Ok(mut child) => {
                    std::thread::spawn(move || child.wait());
                }
                Err(e) => self.app.notice(e.to_string()),
            }
            return;
        }
        self.dismiss();
        self.app.apply(if let Some((pair, link)) = pair {
            Action::OpenPair(pair, link)
        } else {
            Action::Connect(address)
        });
    }
    pub(super) fn server_choices(&self, page: bool, rows: &[Candidate], cx: &Context<Self>) -> Div {
        let p = self.palette;
        let hot = self.cursor(rows);
        let mut form = col()
            .flex_1()
            .w_full()
            .child(self.address_bar(page, hot, cx));
        if let Some(raw) = &self.app.view.connection_error {
            form = form.child(self.connection_problem(raw, cx));
        }
        if let Some(preview) = self.pair_preview(hot.and_then(|i| rows.get(i))) {
            form = form.child(preview);
        }
        let mut list = col()
            .id("choices")
            .mt(px(10.))
            .track_scroll(&self.choices)
            .flex_1()
            .overflow_y_scroll();
        let mut last = None;
        let mut tailnet = false;
        let mut index = 0;
        for (i, candidate) in rows.iter().enumerate() {
            let source = candidate.source;
            if source == Source::Typed && rows.len() == 1 {
                // With no alternative, the Connect button already says what Enter will do.
                continue;
            }

            let title = heading(source);
            if last != Some(title) {
                last = Some(title);
                let mut header = row()
                    .h(px(GROUP))
                    .flex_none()
                    .justify_between()
                    .px(px(10.))
                    .pt(px(6.))
                    .child(caption(title, p));
                if source == Source::Tailnet {
                    tailnet = true;
                    header = header.child(caption("Look again", p).action(
                        "refresh-devices",
                        cx,
                        Action::LoadDevices,
                    ));
                }
                list = list.child(header);
                index += 1;
            }
            let selected = hot == Some(i);
            if selected && self.app.view.connect.cursor.is_some() {
                self.choices.scroll_to_item(index);
            }
            let icon = match source {
                Source::Recent(_) => glyph(Icon::Clock, p.ink_2),
                Source::Site | Source::Saved(_) => glyph(Icon::Bookmark, p.ink_2),
                Source::Typed => glyph(Icon::Host, p.accent),
                _ => glyph(Icon::Host, if candidate.online { p.ink_2 } else { p.ink_3 }),
            };
            let name = if self.layout.pane(Side::Remote) < 510. {
                96.
            } else if page {
                160.
            } else {
                116.
            };
            let answer = row()
                .h(px(if page { 34. } else { 32. }))
                .flex_none()
                .rounded(px(7.))
                .pl(px(6.))
                .pr(px(10.))
                .gap(px(6.))
                .when(selected, |s| s.bg(p.pill))
                .child(icon)
                .child(
                    label(candidate.name.clone())
                        .w(px(name - 6.))
                        .flex_none()
                        .when(selected, |s| s.font_weight(STRONG))
                        .when(!candidate.online, |s| s.text_color(p.ink_3)),
                )
                .child(
                    label(candidate.address.clone())
                        .flex_1()
                        .text_color(p.ink_3),
                )
                .when(!candidate.online, |s| s.child(detail("Offline", p.ink_3)))
                .when(selected, |s| s.child(glyph(Icon::ArrowRight, p.accent)));
            if candidate.online {
                list = list.child(
                    answer
                        .hover(move |s| s.bg(p.hover))
                        .tap(("choice", i), cx, move |this| this.go(Some(i), false))
                        .tooltip(hint(candidate.destination.clone(), p)),
                );
            } else {
                list = list.child(answer)
            }
            index += 1;
        }
        if page && self.app.book.sites.is_empty() {
            list = list.child(self.site_picker(cx));
        }
        if !tailnet {
            list = list.child(self.tailnet(cx));
        }
        #[cfg(windows)]
        {
            list = list.child(
                row()
                    .justify_between()
                    .h(px(32.))
                    .child(caption("Windows Subsystem for Linux", p))
                    .child(button("Show distributions", p).action("wsl", cx, Action::Wsl(None))),
            );
            for (i, distro) in self.app.distros.iter().cloned().enumerate() {
                list = list.child(
                    row()
                        .h(px(32.))
                        .child(glyph(Icon::Host, p.ink_2))
                        .child(label(distro.clone()))
                        .tap(("distro", i), cx, move |d| {
                            d.app.view.address = format!("wsl://{distro}/");
                            d.app.view.connect.cursor = None;
                            d.app.apply(Action::Wsl(Some(distro.clone())));
                        }),
                );
            }
        }
        form.child(list)
    }

    fn tailnet(&self, cx: &Context<Self>) -> Div {
        let (verb, message) = if !self.app.view.connect.tailnet {
            (Some("Show devices"), "")
        } else {
            match &self.app.devices {
                Devices::Idle | Devices::Loading => (None, "Looking for devices…"),
                Devices::Failed(error) => (Some("Try again"), error.as_str()),
                Devices::Ready(list) if list.is_empty() => {
                    (Some("Look again"), "No other devices on this tailnet.")
                }
                Devices::Ready(_) => (Some("Look again"), "No matching devices."),
            }
        };
        let p = self.palette;
        col()
            .flex_none()
            .when_some(verb, |s, text| {
                s.child(self.source_row(Icon::Devices, "Tailscale", text).action(
                    "devices",
                    cx,
                    Action::LoadDevices,
                ))
            })
            .when(!message.is_empty(), |s| {
                s.child(
                    div()
                        .text_size(px(12.))
                        .text_color(p.ink_2)
                        .px(px(10.))
                        .py(px(6.))
                        .child(message.to_owned()),
                )
            })
    }

    fn source_row(&self, icon: Icon, name: &'static str, action: &'static str) -> Div {
        let p = self.palette;
        row()
            .h(px(37.))
            .flex_none()
            .px(px(8.))
            .gap(px(8.))
            .rounded(px(7.))
            .hover(move |s| s.bg(p.hover))
            .child(glyph(icon, p.ink_2).size(px(21.)))
            .child(label(name).flex_1())
            .child(detail(action, p.ink_3))
    }

    fn site_picker(&self, cx: &Context<Self>) -> impl IntoElement {
        self.source_row(Icon::Open, "Import sites", "FileZilla or Cyberduck")
            .tap("saved-sites", cx, |d| d.ask(Dialog::Sites, ""))
    }
}
