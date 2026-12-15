//! The shelf: places here, hosts elsewhere, saved pairs, and at its foot transfers and
//! settings. It can be put away; everything on it is also reachable from a tab.
use super::*;
use crate::model::Place;
use engine::address::Request;
use explorer::Location;
use kit::heading;

pub(super) const FOOT: f32 = 9.;

/// Something on the shelf: a place, a host, a pair. The one you are in is filled.
fn entry(icon: Icon, name: impl Into<SharedString>, current: bool, p: Palette) -> kit::Line {
    kit::line(p)
        .aside()
        .glyph(icon, p.ink_2)
        .name(name)
        .current(current)
}

impl Desktop {
    pub(super) fn shelf(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let transfers = self.view.transfers;
        // The shelf's top row is part of the title bar: the lights on macOS, the button
        // that puts the shelf away, and room to drag the window by.
        let hide = control(Icon::Sidebar, p)
            .mb(px(super::rail::LIFT))
            .tap("hide-shelf", cx, Desktop::toggle_shelf)
            .hint(self.keys("Put the shelf away", Cmd::Shelf), p);
        let mut head = row()
            .h(px(RAIL))
            .flex_none()
            .items_end()
            .gap(px(6.))
            .when(cfg!(target_os = "macos"), |s| s.pl(px(68.)));
        head = if transfers {
            head.child(control(Icon::Back, p).mb(px(super::rail::LIFT)).tap(
                "back-to-places",
                cx,
                |d: &mut Self| d.view.transfers = false,
            ))
            .child(
                label("Transfers")
                    .font_weight(STRONG)
                    .mb(px(super::rail::LIFT + 5.)),
            )
            .child(kit::window::grip("shelf-grip", cx))
            .child(hide)
        } else {
            head.child(hide).child(kit::window::grip("shelf-grip", cx))
        };
        let mut side = col()
            .w(px(metric::SIDEBAR))
            .flex_none()
            .h_full()
            .bg(p.back)
            .px(px(8.))
            .pb(px(FOOT))
            .child(head);
        if transfers {
            return side.child(Reveal::Next.show("queue-in-shelf", self.transfers_list(cx)));
        }
        side = side.child(Reveal::Back.show("places-back", self.places(cx)));
        let crossing = self.transfer_badge();
        let mut queue = entry(Icon::Transfers, "Transfers", false, p);
        if crossing > 0 {
            queue = queue.trail(word(crossing.to_string()).text_color(p.accent));
        }
        side.child(
            queue
                .into_row()
                .tap("all-transfers", cx, |d: &mut Self| d.view.transfers = true),
        )
        .children(self.update_action().map(|update| update.shelf_entry(p, cx)))
        .child(
            entry(Icon::Sliders, "Settings", self.settings.is_some(), p)
                .into_row()
                .tap("settings", cx, Desktop::open_settings)
                .button_label("Settings")
                .aria_selected(self.settings.is_some()),
        )
    }

    /// Go to a host from the shelf: to the tab already showing it, or in a new one.
    fn go_there(&mut self, host: String) {
        let showing = self.app.folders.on_host(&host).next().map(|tab| tab.id);
        if let Some(id) = showing {
            return self.apply(Action::Bring(id));
        }
        let side = self.app.folders.connection_pane();
        self.apply(Action::OpenIn(side, Request::new(host, None)));
    }

    fn places(&self, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let app = &self.app;
        let fronts: Vec<_> = app.folders.fronts().map(|(_, tab)| tab).collect();
        let browsing = self.settings.is_none();
        let mut list = col()
            .id("places")
            .overflow_y_scroll()
            .flex_1()
            .child(heading("Here", p));
        for (i, place) in self.view.places.iter().enumerate() {
            let dest = engine::transfer::Node::Local(place.path.clone());
            let current = browsing && fronts.iter().any(|tab| tab.shows(&dest));
            list = list.child(
                entry(place.icon, place.name.clone(), current, p)
                    .into_row()
                    .tap(("place", i), cx, move |d: &mut Self| {
                        d.go_to_folder(dest.clone(), None)
                    }),
            );
        }
        // A folder in front that is none of the usual places is listed as itself.
        for (i, tab) in fronts.iter().enumerate() {
            let at = &tab.folder.path;
            if tab.is_here()
                && let Location::Local(path) = at
                && !self.view.places.iter().any(|place| &place.path == path)
            {
                list = list.child(
                    entry(Icon::Laptop, at.leaf().to_owned(), browsing, p)
                        .into_row()
                        .action(("here", i), cx, Action::Bring(tab.id)),
                );
            }
        }

        list = list.child(heading("Elsewhere", p).mt(px(10.)));
        // Hosts with a session first, then the ones with a tab that lost theirs, then
        // a few that were open recently.
        let mut hosts: Vec<String> = app.pool.keys().cloned().collect();
        for tab in app.folders.iter() {
            if let Place::Host(host) = &tab.place
                && !hosts.contains(host)
            {
                hosts.push(host.clone());
            }
        }
        let open = hosts.len();
        for pair in &app.book.recent {
            if hosts.len() >= open + 4 {
                break;
            }
            if !hosts.contains(&pair.host) {
                hosts.push(pair.host.clone())
            }
        }
        for (i, host) in hosts.into_iter().enumerate() {
            let front = browsing && fronts.iter().any(|tab| tab.host() == Some(host.as_str()));
            let reachable = i < open;
            let arriving = app
                .folders
                .on_host(&host)
                .filter_map(|tab| words::jobs::arriving(&app.jobs, &tab.node()?))
                .reduce(f32::max);
            let mut item = entry(
                if app.catalog.entry(&host).is_some_and(|e| e.tailnet)
                    || crate::model::catalog::tailnet_name(&host).is_some()
                {
                    Icon::Devices
                } else {
                    Icon::Host
                },
                words::paths::host_label(&app.book, &host),
                front,
                p,
            )
            .quiet(!reachable);
            if let Some(share) = arriving {
                item = item.trail(word(format!("{}%", (share * 100.) as u32)).text_color(p.accent));
            }
            let to = host.clone();
            list = list.child(
                item.into_row()
                    .tap(("host", i), cx, move |d: &mut Self| d.go_there(to.clone()))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |d, e: &MouseDownEvent, _, cx| {
                            let showing = d.app.folders.on_host(&host).next().map(|t| t.id);
                            if let Some(id) = showing {
                                d.open_menu(Menu::Tab(id), e.position);
                                cx.notify()
                            }
                        }),
                    ),
            );
        }

        if !app.book.pairs.is_empty() {
            let current = app.pair();
            list = list.child(heading("Pairs", p).mt(px(10.)));
            for (i, pair) in app.book.pairs.iter().enumerate() {
                list = list.child(
                    entry(
                        Icon::Bookmark,
                        pair.name.clone(),
                        browsing && current.as_ref().is_some_and(|c| c.same(pair)),
                        p,
                    )
                    .into_row()
                    .action(("saved", i), cx, Action::OpenPair(pair.clone(), true))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                            this.open_menu(Menu::RemovePair(i), e.position);
                            cx.notify()
                        }),
                    ),
                );
            }
        }
        list
    }
}
