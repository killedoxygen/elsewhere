//! Only change the picker presentation. Keep the actual alias in every
//! candidate so choosing a grouped route preserves its SSH configuration.
use super::*;

impl Desktop {
    pub(super) fn present_aliases(&self, tab: TabId, rows: &mut Vec<Candidate>) {
        let Some(tab) = self.app.folders.tab(tab) else {
            return;
        };
        let ask = &tab.ask;
        let searching = !ask.address.trim().is_empty();
        rows.retain_mut(|row| {
            if row.source != Source::Config {
                return true;
            }
            let Some(entry) = self.app.catalog.entry(&row.destination) else {
                return true;
            };
            if entry.reason.is_some() && !ask.show_hidden_hosts && !searching {
                return false;
            }
            if !ask.show_addresses && !searching {
                row.name.clone_from(&entry.name);
            }
            if ask.show_addresses {
                row.address.clone_from(&entry.address);
            } else if let Some(reason) = &entry.reason {
                row.address = reason.explanation();
            } else if entry.tailnet {
                row.address.clear();
            }
            true
        });
    }

    pub(in crate::ui) fn toggle_aliases(&mut self, tab: TabId, addresses: bool) {
        if let Some(tab) = self.app.folders.tab_mut(tab) {
            let ask = &mut tab.ask;
            if addresses {
                ask.show_addresses = !ask.show_addresses
            } else {
                ask.show_hidden_hosts = !ask.show_hidden_hosts
            }
            ask.cursor = None;
        }
    }

    pub(super) fn alias_header(&self, tab: TabId, typed: bool, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let Some(state) = self.app.folders.tab(tab) else {
            return div();
        };
        let ask = &state.ask;
        let hidden = self.app.catalog.hidden;
        let side = self.app.folders.side_of(tab).unwrap_or(self.shown());
        let narrow = self.layout.pane(side) < 410.;
        let mut header = row()
            .h(px(GROUP))
            .flex_none()
            .pl(px(10.))
            .pr(px(4.))
            .gap(px(5.))
            .child(
                caption(
                    if narrow {
                        "SSH config"
                    } else {
                        "From your SSH config"
                    },
                    p,
                )
                .flex_1(),
            );
        if hidden > 0 && !typed {
            let open = ask.show_hidden_hosts;
            let name = if open {
                "Show fewer".to_owned()
            } else {
                format!("{hidden} hidden")
            };
            header = header.child(
                row()
                    .gap(px(2.))
                    .px(px(5.))
                    .rounded(px(kit::radius::CONTROL))
                    .h(px(26.))
                    .hover(move |s| s.bg(p.hover))
                    .child(detail(name.clone(), p.ink_2))
                    .child(
                        glyph(
                            if open {
                                Icon::ChevronDown
                            } else {
                                Icon::ChevronRight
                            },
                            p.ink_2,
                        )
                        .size(px(15.)),
                    )
                    .tap(("hidden-aliases", tab), cx, move |d: &mut Self| {
                        d.toggle_aliases(tab, false)
                    })
                    .role(Role::Button)
                    .aria_label(name)
                    .tooltip(hint(
                        self.keys("Grouped aliases and local entries", "⇧ H"),
                        p,
                    )),
            );
        }
        header.child(self.address_toggle(tab, ask.show_addresses, "ssh-addresses", cx))
    }

    pub(super) fn address_toggle(
        &self,
        tab: TabId,
        shown: bool,
        key: &'static str,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette;
        let label = if shown {
            "Hide addresses"
        } else {
            "Show addresses"
        };
        control(Icon::Eye, p)
            .when(shown, |b| b.bg(p.pill))
            .tap((key, tab), cx, move |d: &mut Self| {
                d.toggle_aliases(tab, true)
            })
            .role(Role::Button)
            .aria_label(label)
            .when(self.menu.is_none(), |button| {
                button.tooltip(hint(self.keys(label, "I"), p))
            })
    }
}
