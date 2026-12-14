//! The menus about where a folder is: its tab, the folders beside a part of its path,
//! and the pair the two in front make.
use super::*;

impl Desktop {
    /// Resolve the full trail only on demand. Put the nearest parent first.
    pub(super) fn ancestors_menu(&self, m: &mut MenuList, side: PaneId) {
        let pane = self.app.pane(side);
        if !pane.back.is_empty() {
            m.action(
                Icon::Back,
                "Back",
                "Alt ←",
                Action::History(side, explorer::folder::Nav::Back),
            );
        }
        if !pane.forward.is_empty() {
            m.action(
                Icon::Forward,
                "Forward",
                "Alt →",
                Action::History(side, explorer::folder::Nav::Forward),
            );
        }
        m.run(Icon::GoTo, "Edit path", "Ctrl L", move |d| {
            d.open_path(side)
        });
        m.copy("Copy path", "", pane.path.label());
        let parents = words::crumbs::trail(&pane.path, &pane.home);
        if parents.len() > 1 {
            m.gap();
            m.heading("Enclosing folders");
            for (i, parent) in parents.into_iter().rev().skip(1).enumerate() {
                m.action(
                    if i == 0 { Icon::Up } else { Icon::Folder },
                    parent.name,
                    if i == 0 { "Alt ↑" } else { "" },
                    Action::Navigate(side, parent.location),
                );
            }
        }
    }

    pub(super) fn tabs_menu(&self, m: &mut MenuList, side: PaneId) {
        let folders = &self.app.folders;
        let front = folders.front(side).id;
        for pane in folders.panes() {
            if pane != side && !self.layout.compact {
                continue;
            }
            if pane == side && folders.count(side) == 1 {
                continue;
            }
            m.heading(if pane == side {
                "Other tabs"
            } else {
                "Other pane"
            });
            for tab in folders.stack(pane).filter(|tab| tab.id != front) {
                let name = self.tab_name(tab);
                m.action(
                    if tab.is_here() {
                        Icon::Laptop
                    } else {
                        Icon::Host
                    },
                    name,
                    "",
                    Action::Bring(tab.id),
                );
            }
        }
    }

    /// Open the menu of the folders beside one part of a path, reading them if need be.
    pub(in crate::ui) fn open_beside(&mut self, side: PaneId, step: usize, at: Point<Pixels>) {
        self.open_menu(Menu::Beside(side, step), at);
        let pane = self.app.pane(side);
        let steps = words::crumbs::trail(&pane.path, &pane.home);
        if let Some(parent) = steps.get(step).and_then(|s| s.location.parent()) {
            self.app.read_beside(side, parent);
        }
    }

    pub(super) fn beside_menu(&self, m: &mut MenuList, side: PaneId, step: usize) {
        let pane = self.app.pane(side);
        let steps = words::crumbs::trail(&pane.path, &pane.home);
        let Some(crumb) = steps.get(step) else { return };
        let Some(parent) = crumb.location.parent() else {
            m.say("Nothing is beside the top.");
            return;
        };
        m.heading(format!(
            "In {}",
            words::paths::shorten(&parent.label(), &pane.home.label())
        ));
        match pane.branch(&parent) {
            Some(explorer::folder::Branch::Ready(entries)) => {
                let current = crumb.location.leaf();
                let order = pane.branch_order(&parent).unwrap_or_default();
                for &index in order.iter() {
                    let entry = &entries[index];
                    if entry.kind != Kind::Folder {
                        continue;
                    }
                    let to = parent.child(&entry.name);
                    m.toggle(entry.name.clone(), "", entry.name == current, move |d| {
                        d.menu = None;
                        d.apply(Action::Navigate(side, to.clone()))
                    });
                }
            }
            Some(explorer::folder::Branch::Failed(why)) => m.say(why.clone()),
            _ => m.say("Reading…"),
        }
    }

    /// What a tab is about: its place, and what can be done with the tab itself.
    pub(super) fn tab_menu(&self, m: &mut MenuList, id: TabId) {
        let app = &self.app;
        let Some(tab) = app.folders.tab(id) else {
            return;
        };
        let Some(side) = app.folders.side_of(id) else {
            return;
        };
        match &tab.place {
            Place::Host(host) => {
                let address = app
                    .hosts
                    .iter()
                    .find(|h| &h.alias == host)
                    .map(|h| h.detail())
                    .filter(|d| !d.is_empty() && d != host)
                    .or_else(|| {
                        (words::paths::host_label(&app.book, host) != *host).then(|| host.clone())
                    })
                    .unwrap_or_default();
                let session = app.pool.get(host);
                let under = match (&address, session) {
                    (a, Some(session)) if a.is_empty() => session.transport().label().to_owned(),
                    (a, Some(session)) => format!("{a}, {}", session.transport().label()),
                    (a, None) => a.clone(),
                };
                m.title(words::paths::host_label(&app.book, host), under);
            }
            Place::Here => m.title("This computer", ""),
            Place::Asking => m.title("Nowhere yet", ""),
        }
        if !app.folders.is_front(id) && (tab.ticked || app.stage(id) == Stage::Open) {
            m.toggle("Add as extra destination", "", tab.ticked, move |d| {
                d.apply(Action::Tick(id))
            });
        }
        if app.folders.count(side) > 1 {
            for (label, axis) in [
                ("Move to new pane on right", Axis::Columns),
                ("Move to new pane below", Axis::Rows),
            ] {
                m.run(Icon::GoTo, label, "", move |d| {
                    d.prepare_split();
                    d.app.folders.split_off(id, axis);
                });
            }
        }
        if tab.place != Place::Asking {
            if app.folders.multiple() {
                if app.folders.pane_count() == 2 {
                    m.action(
                        Icon::GoTo,
                        if app.folders.count(side) == 1 {
                            "Swap panes"
                        } else {
                            "Move to other pane"
                        },
                        "",
                        Action::Cross(id),
                    );
                } else {
                    for other in app.folders.panes().into_iter().filter(|&p| p != side) {
                        let name = self.tab_name(app.folders.front(other));
                        m.run(Icon::GoTo, format!("Move to {name}"), "", move |d| {
                            d.close_fields();
                            d.app.close_comparison();
                            d.app.folders.move_to(id, other);
                        });
                    }
                }
            }
            m.action(Icon::Copy, "Open again behind", "", Action::Again(id));
        }
        match &tab.place {
            Place::Host(host) => {
                m.action(
                    Icon::Refresh,
                    "Reconnect",
                    "",
                    Action::Reconnect(host.clone()),
                );
                m.action(
                    Icon::Eject,
                    "Disconnect",
                    "",
                    Action::Disconnect(host.clone()),
                );
                m.gap();
                m.copy("Copy its address", "", host.clone());
                if let Some(session) = app.pool.get(host) {
                    if let Some(fingerprint) = &session.fingerprint {
                        m.copy("Copy its key", "", fingerprint.clone());
                    }
                    if let Some(account) = session.account.clone() {
                        m.run(Icon::Trash, "Forget the kept password", "soft", move |d| {
                            d.app.forget_password(account.clone())
                        });
                    }
                }
                if !app.book.sites.iter().any(|site| {
                    engine::address::Request::parse(&site.address).is_ok_and(|r| &r.host == host)
                }) {
                    m.ask(
                        Icon::Bookmark,
                        "Keep as a site…",
                        "",
                        Dialog::SiteName(None, host.clone()),
                        host.clone(),
                    );
                }
            }
            Place::Here => {
                m.gap();
                m.run(Icon::Folder, "Choose a folder…", "", move |d| {
                    d.pending_browse = Some(side)
                });
                for place in &self.view.places {
                    let location = place.location.clone();
                    let here = location == tab.folder.path;
                    let mut item = m.item(place.icon, place.name.clone(), "");
                    if here {
                        item = item.trail(glyph(Icon::Check, self.palette.ink_2).size(px(17.)))
                    }
                    m.add(item, move |d| {
                        d.apply(Action::Bring(id));
                        d.apply(Action::Navigate(side, location.clone()))
                    })
                }
            }
            Place::Asking => (),
        }
        m.gap();
        m.run(Icon::Sidebar, "Pane layout…", "", move |d| {
            d.open_menu(Menu::Panes(side), d.pane_anchor(side))
        });
        m.action(Icon::Close, "Close", "Ctrl W", Action::CloseTab(id));
        if app.folders.count(side) > 1 {
            m.action(Icon::Close, "Close the others", "", Action::CloseOthers(id));
        }
    }

    /// Both folders: what they have to do with each other.
    pub(super) fn pair_menu(&self, m: &mut MenuList) {
        let app = &self.app;
        let name = |side: PaneId| {
            let tab = app.folders.front(side);
            match tab.host() {
                // A host's own home is just the host.
                Some(host) if tab.folder.path == tab.folder.home => {
                    words::paths::host_label(&app.book, host)
                }
                Some(host) => format!(
                    "{} on {}",
                    tab.folder.path.leaf(),
                    words::paths::host_label(&app.book, host)
                ),
                None => tab.folder.path.leaf(),
            }
        };
        m.heading(format!(
            "{} and {}",
            name(app.folders.pair()[0]),
            name(app.folders.pair()[1])
        ));
        if self.comparing() {
            m.action(Icon::Close, "Stop comparing", "Esc", Action::CloseCompare)
        } else {
            m.action(Icon::Swap, "Compare", "Ctrl ⇧ S", Action::Compare)
        }
        if let Some(pair) = app.pair() {
            if let Some(saved) = app.book.pairs.iter().find(|p| p.same(&pair)) {
                m.action(
                    Icon::Bookmark,
                    "Forget this pair",
                    "",
                    Action::Forget(saved.clone()),
                )
            } else {
                m.ask(
                    Icon::Bookmark,
                    "Save as a pair…",
                    "Ctrl ⇧ D",
                    Dialog::Pin,
                    pair.name,
                )
            }
        }
        m.action(Icon::Stepper, "Swap sides", "", Action::SwapSides);
        if app.pair().is_some() || app.linked.is_some() {
            m.gap();
            m.toggle("Browse together", "", app.linked.is_some(), |d| {
                d.apply(Action::ToggleLink);
            });
        }
    }
}
