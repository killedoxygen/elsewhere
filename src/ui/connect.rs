//! A tab that is nowhere yet asks one question, "Where to?", and offers everywhere it
//! knows of: saved sites and pairs, SSH aliases, tailnet devices, folders on this computer.
mod address;
mod aliases;
mod choices;
pub(in crate::ui) mod form;
mod meeting;
pub(super) use meeting::Choice;

use super::*;
use engine::{address::Request, remote::Transport, tailscale::Devices};
use explorer::Location;
use words::picker::{self, Candidate, Source};
use workspace::RAIL;

const GROUP: f32 = 30.;
pub(super) const ADDRESS_HINT: &str = "Host, alias or user@host";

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
        self.present_aliases(tab, &mut rows);
        // The name alone is ambiguous when the same project is on several
        // hosts. The selected pair also shows which local folder it will open.
        for row in &mut rows {
            let pair = match row.source {
                Source::Recent(i) => self.app.book.recent.get(i),
                Source::Saved(i) => self.app.book.pairs.get(i),
                _ => None,
            };
            if let Some(pair) = pair {
                let host = words::paths::host_label(&self.app.book, &pair.host);
                let (_, remote) = words::paths::of_pair(&self.app, pair);
                row.address = if remote.path.starts_with("~/") {
                    format!("{host}    {}", remote.path)
                } else if pair.name == host {
                    remote.path
                } else {
                    host
                };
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
            let here = self
                .app
                .folders
                .panes()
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
        self.choices
            .entry(tab)
            .or_default()
            .set_offset(Point::default());
    }

    /// Compact panes edit the active location directly in the header.
    pub(in crate::ui) fn inline_picker(&self, side: PaneId) -> bool {
        !self.app.folders.empty()
            && (self.layout.rect(side).height < 520.
                || self.app.folders.pane_count() > 2
                || self.app.folders.other(side).is_some_and(|peer| {
                    self.app.stage(self.app.folders.front(peer).id) == Stage::Asking
                }))
    }

    /// The page width and the margin from the folder's edge, for a folder this wide.
    pub(in crate::ui) fn page(&self, side: PaneId) -> (f32, f32) {
        let width = self.layout.pane(side);
        if self.inline_picker(side) {
            return ((width - 12.).min(728.), 6.);
        }
        let margin = if width < 440. { 16. } else { 34. };
        let field = (width - margin * 2.).min(562.);
        (
            field,
            if self.app.folders.empty() {
                (width - field) / 2.
            } else {
                margin
            },
        )
    }

    /// Where the protocols menu opens: under the words that offer it.
    pub(super) fn protocol_anchor(&self) -> Point<Pixels> {
        let side = self.app.folders.active;
        let (_, margin) = self.page(side);
        if self.inline_picker(side) {
            return point(
                px(self.layout.left_of(side) + margin),
                px(self.layout.top(side) + RAIL),
            );
        }
        point(
            px(self.layout.left_of(side) + margin),
            px(self.layout.top(side)
                + RAIL
                + metric::ADDRESS
                + if self.layout.rect(side).height >= 520. {
                    80.
                } else {
                    56.
                }),
        )
    }

    fn picker_title(&self, width: f32) -> Div {
        const TITLE: &str = "Where to?";
        const FULL: &str = "Pick a place or type an address";
        let fits = |suffix: &str, size: f32| {
            let Some(text) = &self.text else { return false };
            let title = kit::measure(text, TITLE, size, STRONG);
            title + kit::measure(text, suffix, size, kit::PLAIN) + size * 0.4 <= width
        };
        let (qualifier, size) = [(FULL, 22.), (FULL, 18.), ("Choose a host or folder", 18.)]
            .into_iter()
            .find(|(hint, size)| fits(hint, *size))
            .unwrap_or(("", 18.));
        self.sentence(TITLE, qualifier)
            .text_size(px(size))
            .line_height(px(28.))
            .flex_none()
            .mb(px(10.))
    }

    /// The page a tab shows while it is nowhere.
    pub(super) fn where_to(&self, id: TabId, cx: &mut Context<Self>) -> Div {
        let side = self.app.folders.side_of(id).unwrap_or(self.shown());
        let (width, margin) = self.page(side);
        let rows = self.candidates(id);
        let hot = self.cursor(id, &rows);
        let Some(tab) = self.app.folders.tab(id) else {
            return div();
        };
        let roomy = self.layout.rect(side).height >= 520.;
        let inside = self.inline_picker(side);
        let mut page = col()
            .w(px(width))
            .ml(px(margin))
            .mt(px(if inside {
                0.
            } else if roomy {
                38.
            } else {
                14.
            }))
            .flex_1()
            .min_h_0()
            .pb(px(10.))
            .when(!inside, |page| {
                page.child(self.picker_title(width))
                    .child(self.address_field(id, hot.is_some(), None, cx))
            });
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
                    d.app.folders.focus(side);
                    d.view.focus_address = Focus::Take;
                    cx.notify()
                }),
            )
    }

    /// The page a tab shows while its host is being reached and has asked nothing.
    pub(super) fn reaching(&self, id: TabId, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let side = self.app.folders.side_of(id).unwrap_or(self.shown());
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
            "Still waiting for an answer"
        } else {
            ""
        };
        col().size_full().relative().child(
            col()
                .w(px(width))
                .ml(px(margin))
                .mt(px(if self.layout.rect(side).height >= 520. {
                    38.
                } else {
                    14.
                }))
                .gap(px(14.))
                .child(
                    self.sentence(format!("Reaching {name}"), qualify)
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
            format!("Also opens {} in the other pane", local.path),
            self.palette.ink_3,
        )))
    }

    /// Ask the system for a folder on this computer and open it on one side.
    pub(super) fn browse_folder(&mut self, side: PaneId, cx: &mut Context<Self>) {
        self.menu = None;
        let tab = self.app.folders.front(side).id;
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose folder".into()),
        });
        cx.spawn(async move |this, cx| {
            let selection = selection.await;
            let _ = this.update(cx, |d, cx| {
                if d.app.folders.side_of(tab) != Some(side) || !d.app.folders.is_front(tab) {
                    return;
                }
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
