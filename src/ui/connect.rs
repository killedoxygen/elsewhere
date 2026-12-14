//! A tab that is nowhere yet asks one question, "Where to?", and offers everywhere it
//! knows of: saved sites and pairs, SSH aliases, tailnet devices, folders on this computer.
mod address;
pub(in crate::ui) mod form;
mod meeting;
pub(super) use meeting::Choice;

use super::*;
use engine::{address::Request, remote::Transport, tailscale::Devices};
use explorer::Location;
use words::picker::{self, Candidate, Source};
use workspace::RAIL;

const GROUP: f32 = 30.;
const CHOICE: f32 = 32.;

fn heading(source: Source) -> &'static str {
    match source {
        Source::Site => "Saved sites",
        Source::Saved(_) => "Pairs",
        Source::Recent(_) => "Recently",
        Source::Config => "From your SSH config",
        Source::Tailnet => "On your tailnet",
        Source::Typed => "As typed",
    }
}

impl Desktop {
    /// What a tab's question could be answered with, given what has been typed.
    pub(super) fn candidates(&self, tab: TabId) -> Vec<Candidate> {
        let typed = self
            .app
            .folders
            .tab(tab)
            .map_or("", |tab| tab.ask.address.as_str());
        let devices = match &self.app.devices {
            Devices::Ready(list) if self.view.tailnet => Some(list.as_slice()),
            _ => None,
        };
        let mut rows = picker::with_places(&self.app.book, &self.app.hosts, devices, typed);
        if let Some(row) = rows.iter_mut().find(|r| r.source == Source::Typed)
            && let Ok(request) = Request::parse(&row.destination)
        {
            let transport = Transport::choose(
                &request.host,
                self.app.preferences.system_ssh,
                &self.app.hosts,
            );
            row.name = words::paths::host_label(&self.app.book, &request.host);
            row.address = transport.label().into();
            if let Some(path) = request.path {
                row.address.push_str("     ");
                row.address.push_str(&path);
            }
        } else {
            // Partial URLs are editable, but must not be selectable results.
            rows.retain(|row| row.source != Source::Typed);
        }
        // A pair says both of its folders, each from its own home.
        for row in &mut rows {
            let pair = match row.source {
                Source::Recent(i) => self.app.book.recent.get(i),
                Source::Saved(i) => self.app.book.pairs.get(i),
                _ => None,
            };
            if let Some(pair) = pair {
                let (local, remote) = words::paths::of_pair(&self.app, pair);
                row.address = format!("{} with {}", remote.path, local.path);
            }
        }
        rows
    }

    fn cursor(&self, tab: TabId, rows: &[Candidate]) -> Option<usize> {
        let ask = &self.app.folders.tab(tab)?.ask;
        ask.cursor
            .filter(|&i| rows.get(i).is_some_and(|r| r.online))
            .or_else(|| picker::default_cursor(rows, &ask.address))
    }

    /// Move the highlight to the next or the previous answer that can be chosen.
    pub(super) fn choose(&mut self, tab: TabId, down: bool) {
        let rows = self.candidates(tab);
        let at = self.cursor(tab, &rows);
        let mut indices = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.online)
            .map(|(i, _)| i);
        let next = if down {
            indices.find(|&i| at.is_none_or(|a| i > a))
        } else {
            indices.rfind(|&i| at.is_none_or(|a| i < a))
        }
        .or(at);
        if let Some(tab) = self.app.folders.tab_mut(tab) {
            tab.ask.cursor = next;
        }
    }

    /// Go where the highlighted answer leads, or where the clicked one does.
    pub(super) fn go(&mut self, tab: TabId, clicked: Option<usize>, new_window: bool) {
        let rows = self.candidates(tab);
        let at = clicked.or_else(|| self.cursor(tab, &rows));
        let typed = self
            .app
            .folders
            .tab(tab)
            .map(|tab| tab.ask.address.clone())
            .unwrap_or_default();
        let pair = at.and_then(|i| rows.get(i)).and_then(|r| match r.source {
            Source::Recent(i) => Some((self.app.book.recent[i].clone(), false)),
            Source::Saved(i) => Some((self.app.book.pairs[i].clone(), true)),
            _ => None,
        });
        let Some(address) = picker::resolve(&rows, at, &typed) else {
            return;
        };
        if pair.is_none()
            && let Err(error) = Request::parse(&address)
        {
            if let Some(tab) = self.app.folders.tab_mut(tab) {
                tab.ask.error = Some(error.to_string());
            }
            return;
        }
        if new_window {
            let here = [Side::Left, Side::Right]
                .into_iter()
                .map(|side| self.app.folders.front(side))
                .find(|tab| tab.is_here())
                .map(|tab| tab.folder.path.label());
            let (local, remote) = match &pair {
                Some((pair, _)) => (Some(pair.local.display().to_string()), pair.label()),
                None => (here, address),
            };
            let spawned = std::env::current_exe().and_then(|exe| {
                std::process::Command::new(exe)
                    .args(local)
                    .arg(remote)
                    .spawn()
            });
            match spawned {
                Ok(mut child) => {
                    std::thread::spawn(move || child.wait());
                }
                Err(e) => self.app.notice(e.to_string()),
            }
            return;
        }
        self.dismiss();
        match pair {
            Some((pair, link)) => {
                let request = pair.route(link);
                self.app.open_request(request, Some(tab));
            }
            None => self.apply(Action::Connect(tab, address)),
        }
    }

    /// Clear what a tab's question holds and give its field the keyboard.
    pub(super) fn reset_address(&mut self, tab: TabId, value: &str) {
        if let Some(tab) = self.app.folders.tab_mut(tab) {
            tab.ask.address = value.to_owned();
            tab.ask.cursor = None;
            tab.ask.details = false;
            tab.ask.error = None;
        }
        self.view.focus_address = Focus::Take;
        self.choices.set_offset(Point::default());
    }

    /// The page width and the margin from the folder's edge, for a folder this wide.
    fn page(&self, side: Side) -> (f32, f32) {
        let width = self.layout.pane(side);
        let margin = if width < 440. { 16. } else { 34. };
        ((width - margin * 2.).min(562.), margin)
    }

    /// Where the protocols menu opens: under the words that offer it.
    pub(super) fn protocol_anchor(&self) -> Point<Pixels> {
        let side = self.app.folders.active;
        let (_, margin) = self.page(side);
        point(
            px(self.layout.left_of(side) + margin),
            px(RAIL + 52. + 32. + 58.),
        )
    }

    /// The page a tab shows while it is nowhere.
    pub(super) fn where_to(&self, id: TabId, cx: &Context<Self>) -> Div {
        let side = self.app.folders.side_of(id).unwrap_or(Side::Right);
        let (width, margin) = self.page(side);
        let rows = self.candidates(id);
        let hot = self.cursor(id, &rows);
        let Some(tab) = self.app.folders.tab(id) else {
            return div();
        };
        let roomy = self.layout.height >= 520.;
        let mut page = col()
            .w(px(width))
            .ml(px(margin))
            .mt(px(if roomy { 52. } else { 22. }))
            .flex_1()
            .min_h_0()
            .pb(px(10.))
            .child(
                self.sentence("Where to?", "Pick a place or type an address.")
                    .text_size(px(if width < 400. { 18. } else { 22. }))
                    .line_height(px(28.))
                    .flex_none()
                    .mb(px(14.)),
            )
            .child(self.address_field(id, hot.is_some(), cx));
        if let Some(raw) = &tab.ask.error {
            page = page.child(Reveal::Inline.show(
                ("connection-error", id),
                self.connection_problem(id, raw, cx),
            ));
        }
        if let Some(also) = self.pair_note(hot.and_then(|i| rows.get(i))) {
            page = page.child(also);
        }
        page = page.child(self.choices(id, &rows, hot, cx).with_animation(
            ("destinations", id),
            entrance(205),
            |list, t| {
                list.relative()
                    .top(px((6. * (1. - t)).round()))
                    .opacity(0.52 + 0.48 * t)
            },
        ));
        col()
            .size_full()
            .relative()
            .child(Reveal::Inline.show(("where-to", id), page))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |d, _, _, cx| {
                    d.app.folders.active = side;
                    d.view.focus_address = Focus::Take;
                    cx.notify()
                }),
            )
    }

    /// The page a tab shows while its host is being reached and has asked nothing.
    pub(super) fn reaching(&self, id: TabId, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let side = self.app.folders.side_of(id).unwrap_or(Side::Right);
        let (width, margin) = self.page(side);
        let host = self.app.opening(id).unwrap_or_default().to_owned();
        let name = words::paths::host_label(&self.app.book, &host);
        let waiting = self
            .app
            .folders
            .tab(id)
            .and_then(|tab| tab.ask.started)
            .map(|t| t.elapsed())
            .unwrap_or_default();
        let qualify = if waiting >= motion::SLOW {
            "It has not answered yet."
        } else {
            "This takes a moment."
        };
        col().size_full().relative().child(
            col()
                .w(px(width))
                .ml(px(margin))
                .mt(px(if self.layout.height >= 520. { 52. } else { 22. }))
                .gap(px(14.))
                .child(
                    self.sentence(format!("Reaching {name}."), qualify)
                        .text_size(px(if width < 400. { 18. } else { 22. }))
                        .line_height(px(28.)),
                )
                .child(
                    row()
                        .gap(px(12.))
                        .child(
                            button("Not now", p)
                                .bg(p.pill)
                                .font_weight(STRONG)
                                .gap(px(8.))
                                .child(kit::cap("Esc", p))
                                .action(("cancel-open", id), cx, Action::CancelConnect(id)),
                        )
                        .when(
                            waiting >= motion::WAIT && !self.app.preferences.reduce_motion,
                            |line| line.child(self.waiting_dots(waiting)),
                        ),
                ),
        )
    }

    /// Reuse the connection status wakeup. Fast connections never show a
    /// spinner, and a slow one never keeps a display-rate animation alive.
    fn waiting_dots(&self, waiting: Duration) -> Div {
        let phase = waiting.as_secs_f32() / 1.4;
        row().gap(px(4.)).children((0..3).map(|i| {
            let wave = ((phase - i as f32 * 0.14) * std::f32::consts::TAU).cos();
            div()
                .size(px(4.))
                .rounded_full()
                .bg(self.palette.accent)
                .opacity(0.58 + 0.38 * wave)
        }))
    }

    /// A pair also opens a folder here: say which, before it happens.
    fn pair_note(&self, selected: Option<&Candidate>) -> Option<Div> {
        let pair = match selected?.source {
            Source::Recent(i) => self.app.book.recent.get(i)?,
            Source::Saved(i) => self.app.book.pairs.get(i)?,
            _ => return None,
        };
        let (local, _) = words::paths::of_pair(&self.app, pair);
        Some(row().flex_none().h(px(30.)).px(px(10.)).child(detail(
            format!("Also opens {} across the seam.", local.path),
            self.palette.ink_3,
        )))
    }

    fn choice(&self, icon: Icon, name: String, address: String, selected: bool, live: bool) -> Div {
        let p = self.palette;
        let wide = self.layout.pane(self.app.folders.active) >= 510.;
        row()
            .h(px(CHOICE))
            .flex_none()
            .rounded(px(7.))
            .pl(px(8.))
            .pr(px(10.))
            .gap(px(8.))
            .when(selected, |s| s.bg(p.hover))
            .child(glyph(icon, if live { p.ink_2 } else { p.ink_4 }).size(px(22.)))
            .child(
                label(name)
                    .w(px(if wide { 134. } else { 96. }))
                    .flex_none()
                    .when(selected, |s| s.font_weight(STRONG))
                    .when(!live, |s| s.text_color(p.ink_3)),
            )
            .child(label(address).flex_1().text_color(p.ink_3))
    }

    fn choices(
        &self,
        tab: TabId,
        rows: &[Candidate],
        hot: Option<usize>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette;
        let moved = self
            .app
            .folders
            .tab(tab)
            .is_some_and(|tab| tab.ask.cursor.is_some());
        let typed = self
            .app
            .folders
            .tab(tab)
            .is_some_and(|tab| !tab.ask.address.trim().is_empty());
        let side = self.app.folders.side_of(tab).unwrap_or(Side::Right);
        let mut list = col()
            .id(("choices", tab))
            .mt(px(8.))
            .track_scroll(&self.choices)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        let group = |title: &'static str| {
            row()
                .h(px(GROUP))
                .flex_none()
                .px(px(10.))
                .pt(px(6.))
                .child(caption(title, p))
        };
        let mut last = None;
        let mut tailnet = false;
        let mut index = 0;
        for (i, candidate) in rows.iter().enumerate() {
            let source = candidate.source;
            let title = heading(source);
            if last != Some(title) {
                last = Some(title);
                let mut header = group(title).justify_between();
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
            if selected && moved {
                self.choices.scroll_to_item(index);
            }
            let icon = match source {
                Source::Recent(_) => Icon::Clock,
                Source::Site | Source::Saved(_) => Icon::Bookmark,
                Source::Tailnet => Icon::Devices,
                _ => Icon::Host,
            };
            let mut answer = self.choice(
                icon,
                candidate.name.clone(),
                candidate.address.clone(),
                selected,
                candidate.online,
            );
            if !candidate.online {
                answer = answer.child(detail("Asleep", p.ink_3));
            }
            list = if candidate.online {
                list.child(
                    answer
                        .hover(move |s| s.bg(p.hover))
                        .tap(("choice", i), cx, move |d: &mut Self| {
                            d.go(tab, Some(i), false)
                        })
                        .tooltip(hint(candidate.destination.clone(), p)),
                )
            } else {
                list.child(answer)
            };
            index += 1;
        }
        // Folders on this computer are as good an answer as any host.
        if !typed {
            list = list.child(group("On this computer"));
            for (i, place) in self.view.places.iter().enumerate() {
                let Location::Local(path) = &place.location else {
                    continue;
                };
                let to = path.clone();
                list = list.child(
                    self.choice(
                        place.icon,
                        place.name.to_string(),
                        words::paths::local(&path.display().to_string()),
                        false,
                        true,
                    )
                    .hover(move |s| s.bg(p.hover))
                    .action(("local", i), cx, Action::OpenHere(side, to)),
                );
            }
            list = list.child(group("Something else"));
            list = list.child(
                self.choice(
                    Icon::Sliders,
                    "Enter details".into(),
                    "SFTP, FTPS, FTP, WebDAV or S3, field by field".into(),
                    false,
                    true,
                )
                .hover(move |s| s.bg(p.hover))
                .tap("manual", cx, |d: &mut Self| {
                    d.open_menu(Menu::Protocols, d.protocol_anchor())
                }),
            );
            if self.app.book.sites.is_empty() {
                list = list.child(
                    self.choice(
                        Icon::Open,
                        "Bring sites".into(),
                        "From FileZilla or Cyberduck".into(),
                        false,
                        true,
                    )
                    .hover(move |s| s.bg(p.hover))
                    .tap("bring-sites", cx, |d: &mut Self| d.ask(Dialog::Sites, "")),
                );
            }
        }
        if !tailnet {
            list = list.children(self.tailnet(cx));
        }
        #[cfg(windows)]
        {
            list = list.child(
                self.choice(
                    Icon::Host,
                    "WSL".into(),
                    "Show the Linux distributions on this computer".into(),
                    false,
                    true,
                )
                .hover(move |s| s.bg(p.hover))
                .action("wsl", cx, Action::Wsl(None)),
            );
            for (i, distro) in self.app.distros.iter().cloned().enumerate() {
                let name = distro.clone();
                list = list.child(
                    self.choice(Icon::Host, distro.clone(), String::new(), false, true)
                        .hover(move |s| s.bg(p.hover))
                        .tap(("distro", i), cx, move |d: &mut Self| {
                            d.reset_address(tab, &format!("wsl://{name}/"));
                            d.apply(Action::Wsl(Some(name.clone())));
                        }),
                );
            }
        }
        list
    }

    /// The tailnet is only read when asked. Until then one row offers to.
    fn tailnet(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let p = self.palette;
        let (name, words): (&str, String) = if !self.view.tailnet {
            ("Tailscale", "Show the devices on your tailnet".into())
        } else {
            match &self.app.devices {
                Devices::Idle | Devices::Loading => ("Tailscale", "Looking for devices…".into()),
                Devices::Failed(error) => ("Tailscale", error.clone()),
                Devices::Ready(list) if list.is_empty() => {
                    ("Tailscale", "No other devices on this tailnet".into())
                }
                Devices::Ready(_) => return None,
            }
        };
        Some(
            self.choice(Icon::Devices, name.into(), words, false, true)
                .hover(move |s| s.bg(p.hover))
                .action("devices", cx, Action::LoadDevices),
        )
    }

    /// Ask the system for a folder on this computer and open it on one side.
    pub(super) fn browse_folder(&mut self, side: Side, cx: &mut Context<Self>) {
        self.menu = None;
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose folder".into()),
        });
        cx.spawn(async move |this, cx| {
            let selection = selection.await;
            let _ = this.update(cx, |d, cx| {
                match selection {
                    Ok(Ok(Some(mut items))) => {
                        if let Some(path) = items.pop() {
                            if d.app.folders.front(side).is_here() {
                                d.apply(Action::Navigate(side, Location::Local(path)));
                            } else {
                                d.apply(Action::OpenHere(side, path));
                            }
                        }
                    }
                    Ok(Ok(None)) => (),
                    _ => d
                        .app
                        .notice("Couldn’t open the system file picker. Type the path instead."),
                }
                cx.notify()
            });
        })
        .detach();
    }
}
