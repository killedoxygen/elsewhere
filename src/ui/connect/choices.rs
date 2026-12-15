//! The scrollable suggestions for one picker. Rendered labels never replace connection targets.
use super::*;

use kit::PLAIN;

const NAME_MAX: f32 = 164.;
const NAME_SHARE: f32 = 0.34;

fn heading(source: Source) -> &'static str {
    match source {
        Source::Site => "Saved sites",
        Source::Saved(_) => "Pairs",
        Source::Recent(_) => "Recently",
        Source::Config => "SSH config",
        Source::Tailnet => "On your tailnet",
        Source::Typed => "As typed",
    }
}

impl Desktop {
    fn choice(&self, icon: Icon, name: String, address: String, selected: bool, live: bool) -> Div {
        let p = self.palette;
        row()
            .h(px(if self.app.folders.empty() {
                32.
            } else {
                metric::ROW
            }))
            .flex_none()
            .rounded(px(kit::radius::CONTROL))
            .pl(px(kit::line::EDGE))
            .pr(px(kit::line::GAP))
            .gap(px(8.))
            .when(selected, |s| s.bg(p.hover))
            .child(glyph(icon, if live { p.ink_2 } else { p.ink_4 }).size(px(24.)))
            .child(
                label(name)
                    .when(address.is_empty(), |name| name.flex_1())
                    .when(!address.is_empty(), |name| {
                        name.w(relative(NAME_SHARE))
                            .min_w(px(96.))
                            .max_w(px(NAME_MAX))
                            .flex_none()
                    })
                    .when(selected, |s| s.font_weight(STRONG))
                    .when(!live, |s| s.text_color(p.ink_3)),
            )
            .when(!address.is_empty(), |line| {
                line.child(label(address).flex_1().text_color(p.ink_3))
            })
    }

    fn expanded_choice(&self, icon: Icon, name: &str, address: &str, selected: bool) -> Div {
        let p = self.palette;
        row()
            .flex_none()
            .min_h(px(44.))
            .rounded(px(kit::radius::CONTROL))
            .pl(px(kit::line::EDGE))
            .pr(px(kit::line::GAP))
            .py(px(4.))
            .gap(px(8.))
            .when(selected, |s| s.bg(p.hover))
            .child(glyph(icon, p.ink_2).size(px(24.)))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .line_height(px(18.))
                            .child(name.to_owned())
                            .when(selected, |s| s.font_weight(STRONG)),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(p.ink_2)
                            .child(address.to_owned()),
                    ),
            )
    }

    pub(super) fn choices(
        &self,
        tab: TabId,
        rows: &[Candidate],
        hot: Option<usize>,
        layout: &PickerLayout,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette;
        let ask = &self.app.folders.tab(tab).expect("a visible picker").ask;
        let moved = ask.cursor.is_some();
        let typed = !ask.address.trim().is_empty();
        let mut devices = HashMap::new();
        for row in rows.iter().filter(|row| row.source == Source::Tailnet) {
            *devices.entry(row.name.as_str()).or_insert(0) += 1;
        }
        let side = self.app.folders.side_of(tab).unwrap_or(self.shown());
        let width = layout.width;
        let name_width = ((width - 18.) * NAME_SHARE).clamp(96., NAME_MAX);
        let mut list = col()
            .id(("choices", tab))
            .bg(p.surface)
            .mt(px(layout.list_gap))
            .track_scroll(&self.choices[&tab])
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        let group = |title: &'static str, first: bool| {
            row()
                .h(px(metric::SECTION))
                .flex_none()
                .mt(px(if first { 0. } else { layout.group_gap }))
                .pl(px(10.))
                .pr(px(4.))
                .gap(px(5.))
                .child(detail(title, p.ink_2).font_weight(STRONG).flex_1())
        };
        let mut last = None;
        let mut tailnet = false;
        let mut ssh_header = false;
        let mut index = 0;
        for (i, candidate) in rows.iter().enumerate() {
            let source = candidate.source;
            let title = heading(source);
            if last != Some(title) {
                let mut header = group(title, last.is_none());
                last = Some(title);
                if source == Source::Config {
                    ssh_header = true;
                    header = self.alias_header(header, tab, typed, cx);
                } else if source == Source::Tailnet {
                    tailnet = true;
                    header = header.child(
                        row()
                            .gap(px(8.))
                            .child(caption("Look again", p).action(
                                ("refresh-devices", tab),
                                cx,
                                Action::LoadDevices,
                            ))
                            .child(self.address_toggle(
                                tab,
                                ask.show_addresses,
                                "tail-addresses",
                                cx,
                            )),
                    );
                }
                list = list.child(header);
                index += 1;
            }
            let selected = hot == Some(i);
            if selected && moved {
                self.choices[&tab].scroll_to_item(index);
            }
            let config = (source == Source::Config)
                .then(|| self.app.catalog.entry(&candidate.destination))
                .flatten();
            let icon = match source {
                Source::Config if config.is_some_and(|e| e.tailnet) => Icon::Devices,
                Source::Recent(_) => Icon::Clock,
                Source::Site | Source::Saved(_) => Icon::Bookmark,
                Source::Tailnet => Icon::Devices,
                _ => Icon::Host,
            };
            let device = source == Source::Tailnet;
            let name = &candidate.name;
            let mut address = candidate.address.as_str();
            if device && !typed && !ask.show_addresses {
                address = if devices.get(name.as_str()).is_some_and(|n| *n > 1) {
                    &candidate.destination
                } else {
                    ""
                };
            }
            let expanded = (device || config.is_some())
                && !address.is_empty()
                && (ask.show_addresses || config.is_some_and(|e| e.reason.is_some()))
                && (self.wide(name, STRONG) > name_width
                    || self.wide(address, PLAIN) > width - name_width - 60.);
            let mut answer = if expanded {
                self.expanded_choice(icon, name, address, selected)
            } else {
                self.choice(
                    icon,
                    name.clone(),
                    address.to_string(),
                    selected,
                    candidate.online,
                )
            };
            if !candidate.online {
                answer = answer.child(detail("Asleep", p.ink_3));
            }
            // A pending click must not leave the selected host's tooltip
            // floating over the connection status or enqueue a second open.
            if ask.started.is_some() {
                list = list.child(answer);
                index += 1;
                continue;
            }
            let tooltip = if let Some(entry) = config {
                entry.description(&candidate.destination)
            } else if device && candidate.address != candidate.destination {
                format!("{}  {}", candidate.address, candidate.destination)
            } else {
                candidate.destination.clone()
            };
            let expected = candidate.destination.clone();
            list = if candidate.online {
                list.child(
                    answer
                        .hover(move |s| s.bg(p.hover))
                        .tap(("choice", i), cx, move |d: &mut Self| {
                            if d.candidates(tab).get(i).is_some_and(|row| {
                                row.destination == expected && row.source == source
                            }) {
                                d.go(tab, Some(i), false)
                            }
                        })
                        .role(Role::Button)
                        .aria_label(tooltip.clone())
                        .tooltip(hint(tooltip, p)),
                )
            } else {
                list.child(answer.id(("offline", i)).tooltip(hint(tooltip, p)))
            };
            index += 1;
        }
        if !typed && !ssh_header && self.app.catalog.hidden > 0 {
            let header = group(heading(Source::Config), last.is_none());
            list = list.child(self.alias_header(header, tab, false, cx));
            ssh_header = true;
        }
        if !typed
            && ask.show_hidden_hosts
            && self.app.hosts.iter().any(|h| {
                self.app.catalog.entry(&h.alias).is_some_and(|e| {
                    matches!(e.reason, Some(crate::model::catalog::Reason::Unresolved))
                })
            })
        {
            list = list.child(
                div()
                    .px(px(10.))
                    .py(px(6.))
                    .text_size(px(12.))
                    .text_color(p.ink_2)
                    .child(
                        "Check your network and VPN before removing unused aliases from SSH config",
                    ),
            );
        }
        // Folders on this computer are as good an answer as any host.
        if !typed {
            list = list.child(group("On this computer", last.is_none() && !ssh_header));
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
            list = list.child(group("More options", false));
            list = list.child(
                self.choice(
                    Icon::Sliders,
                    "Enter details".into(),
                    if width < 440. {
                        "Choose protocol"
                    } else {
                        "SFTP, FTP, FTPS, WebDAV or S3"
                    }
                    .into(),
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
                        "Import sites".into(),
                        if width < 400. {
                            "FileZilla or Cyberduck"
                        } else {
                            "From FileZilla or Cyberduck"
                        }
                        .into(),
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
            ("Tailscale", "Show devices".into())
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
}
