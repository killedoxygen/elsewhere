//! The menus about where a folder is: its tab, the folders beside it,
//! and the pair the two in front make.
use super::*;

impl Desktop {
    /// Keep Up first, even when history leads to another folder.
    pub(super) fn navigation_menu(&self, m: &mut MenuList, side: PaneId, include_back: bool) {
        let pane = self.app.pane(side);
        let mut parents = words::crumbs::parents(&pane.path);
        if let Some(parent) = parents.next() {
            let name = words::crumbs::name(&parent, &pane.home);
            m.bound_action(
                Icon::Up,
                format!("Up to {name}"),
                Cmd::Parent,
                Action::Navigate(side, parent),
            );
        }
        for (cmd, icon, to) in [
            (
                Cmd::Back,
                Icon::ArrowLeft,
                pane.back.last().filter(|_| include_back),
            ),
            (Cmd::Forward, Icon::ArrowRight, pane.forward.last()),
        ] {
            if let Some(to) = to {
                let name = words::crumbs::name(to, &pane.home);
                m.named_pane(side, cmd, icon, format!("{} to {name}", cmd.title()));
            }
        }
        m.named_pane(side, Cmd::GoTo, Icon::GoTo, "Edit path");
        m.copy("Copy path", None, pane.path.label());
        for (i, parent) in parents.enumerate() {
            if i == 0 {
                m.gap();
                m.heading("Enclosing folders");
            }
            let name = words::crumbs::name(&parent, &pane.home);
            m.action(Icon::Folder, name, Action::Navigate(side, parent));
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
                    Action::Bring(tab.id),
                );
            }
        }
    }

    /// Open the menu of folders beside the current one, reading them if need be.
    pub(in crate::ui) fn open_beside(&mut self, side: PaneId, at: Point<Pixels>) {
        self.open_menu(Menu::Beside(side), at);
        if let Some(parent) = self.app.pane(side).path.parent() {
            self.app.read_beside(side, parent);
        }
    }

    pub(super) fn beside_menu(&self, m: &mut MenuList, side: PaneId) {
        let pane = self.app.pane(side);
        let Some(parent) = pane.path.parent() else {
            m.say("Nothing is beside the top.");
            return;
        };
        m.heading(format!(
            "In {}",
            words::paths::shorten(&parent.label(), &pane.home.label())
        ));
        match pane.branch(&parent) {
            Some(explorer::folder::Branch::Ready(list)) => {
                let current = pane.path.leaf();
                for &index in list.order.iter() {
                    let entry = &list.entries[index];
                    if entry.kind != Kind::Folder {
                        continue;
                    }
                    let to = parent.child(&entry.name);
                    m.toggle(entry.name.clone(), None, entry.name == current, move |d| {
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
            m.toggle("Add as extra destination", None, tab.ticked, move |d| {
                d.apply(Action::Tick(id))
            });
        }
        if app.folders.count(side) > 1 {
            for (label, axis) in [
                ("Move to new pane on right", Axis::Columns),
                ("Move to new pane below", Axis::Rows),
            ] {
                m.run(Icon::GoTo, label, move |d| {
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
                        Action::Cross(id),
                    );
                } else {
                    for (other, target) in app.folders.fronts().filter(|&(p, _)| p != side) {
                        let name = self.tab_name(target);
                        m.run(Icon::GoTo, format!("Move to {name}"), move |d| {
                            d.close_fields();
                            d.app.close_comparison();
                            d.app.folders.move_to(id, other);
                        });
                    }
                }
            }
            m.action(Icon::Copy, "Duplicate tab", Action::Again(id));
        }
        match &tab.place {
            Place::Host(host) => {
                m.action(Icon::Refresh, "Reconnect", Action::Reconnect(host.clone()));
                m.action(Icon::Eject, "Disconnect", Action::Disconnect(host.clone()));
                m.gap();
                m.copy("Copy its address", None, host.clone());
                if let Some(session) = app.pool.get(host) {
                    if let Some(fingerprint) = &session.fingerprint {
                        m.copy("Copy its key", None, fingerprint.clone());
                    }
                    if let Some(account) = session.account.clone() {
                        m.run(Icon::Trash, "Forget the kept password", move |d| {
                            d.app.forget_password(account.clone())
                        });
                    }
                }
                if !app.book.sites.iter().any(|site| site.matches_host(host)) {
                    let host = host.clone();
                    m.run(Icon::Bookmark, "Keep as a site…", move |d| {
                        d.ask(Dialog::SiteName(None, host.clone()), host.clone())
                    });
                }
            }
            Place::Here => {
                m.gap();
                m.run(Icon::Folder, "Choose a folder…", move |d| {
                    d.pending_browse = Some(id)
                });
            }
            Place::Asking => (),
        }
        if app.stage(id) == Stage::Open {
            if !tab.is_here() {
                m.gap();
            }
            for place in self.places_on(tab.host()) {
                let location = place.node.location();
                let mut item = m.item(place.icon, place.name);
                if location == tab.folder.path {
                    item = item.trail(glyph(Icon::Check, self.palette.ink_2).size(px(17.)))
                }
                m.add(item, move |d| {
                    d.apply(Action::Bring(id));
                    d.apply(Action::Navigate(side, location.clone()))
                })
            }
        }
        m.gap();
        m.pane_layout(side);
        m.bound_action(Icon::Close, "Close tab", Cmd::Close, Action::CloseTab(id));
        if app.folders.count(side) > 1 {
            m.action(Icon::Close, "Close other tabs", Action::CloseOthers(id));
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
            m.stop_comparing()
        } else {
            m.bound_action(Icon::Swap, "Compare", Cmd::Compare, Action::Compare)
        }
        if let Some(pair) = app.pair() {
            if let Some(saved) = app.book.pairs.iter().find(|p| p.same(&pair)) {
                m.action(
                    Icon::Bookmark,
                    "Forget this pair",
                    Action::Forget(saved.clone()),
                )
            } else {
                let save = m.bound(Icon::Bookmark, "Save as a pair…", Cmd::SavePair);
                m.add(save, move |d| d.ask(Dialog::Pin, pair.name.clone()))
            }
        }
        m.action(Icon::Stepper, "Swap sides", Action::SwapSides);
        if app.pair().is_some() || app.linked.is_some() {
            m.gap();
            m.toggle("Browse together", None, app.linked.is_some(), |d| {
                d.apply(Action::ToggleLink);
            });
        }
    }
}
