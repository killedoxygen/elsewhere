//! The shelf: places here, hosts elsewhere, saved pairs, and at its foot transfers and
//! settings. It can be put away; everything on it is also reachable from a tab.
use super::*;
use engine::transfer::Node;
use kit::heading;

pub(super) const FOOT: f32 = 9.;

struct PinDrag {
    owner: EntityId,
    slot: usize,
    node: Node,
}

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
            .button_label("Hide sidebar")
            .hint(self.keys("Hide sidebar", Cmd::Shelf), p);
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
        if self.settings.is_none() {
            side = side.child(self.search_field(self.shown(), cx).mt(px(4.)).mb(px(6.)));
        }
        side = side.child(Reveal::Back.show("places-back", self.places(cx)));
        let crossing = self.transfer_badge();
        let mut queue = entry(Icon::Transfers, "Transfers", false, p);
        if crossing > 0 {
            queue = queue.trail(word(crossing.to_string()).text_color(p.accent));
        }
        side.child(
            entry(Icon::Trash, "Trash", false, p)
                .into_row()
                .tap("trash", cx, |d: &mut Self| {
                    d.open_menu(Menu::Trash(0), point(px(20.), px(d.layout.height - 98.)))
                })
                .button_label("Trash"),
        )
        .child(
            queue
                .into_row()
                .tap("all-transfers", cx, |d: &mut Self| d.view.transfers = true)
                .button_label("Transfers"),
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

    /// Keep a local folder visible when starting a connection. An existing
    /// picker, including the empty workspace, can take focus without a split.
    pub(in crate::ui) fn connect_to_server(&mut self) {
        let folders = &self.app.folders;
        let picker = folders
            .preferred()
            .map(|pane| folders.front(pane).id)
            .find(|&id| self.app.stage(id) == Stage::Asking);
        if let Some(id) = picker {
            self.apply(Action::Bring(id));
        } else if !folders.multiple() && folders.front(folders.active).is_here() {
            self.split_pane(folders.active, Axis::Columns);
        } else {
            self.apply(Action::NewTab(folders.connection_pane()));
        }
    }

    pub(in crate::ui) fn move_pin(&mut self, from: &Node, to: &Node) {
        let prefs = &mut self.app.preferences;
        if prefs.move_pin(from, to) && from.host().is_none() {
            self.view.places = words::places::all(&prefs.kept);
        }
    }

    fn shelf_folders(&self, host: Option<&str>, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let places = self.places_on(host);
        // Highlight the nearest shortcut without inserting a transient row
        // above the drives every time a pane changes folders.
        let mut shown = vec![false; places.len()];
        if self.settings.is_none() {
            for node in self.app.folders.fronts().filter_map(|(_, tab)| tab.node()) {
                if node.host() == host
                    && let Some(index) = words::places::nearest(&places, &node)
                {
                    shown[index] = true;
                }
            }
        }
        let mut list = col()
            .id(format!("folders-{}", host.unwrap_or_default()))
            .flex_none()
            .when(host.is_some(), |list| list.pl(px(kit::line::INDENT)));
        let mut drives_heading = host.is_none();
        let drop_key = match host {
            Some(host) => self
                .app
                .folders
                .host_tab(host)
                .filter(|&id| self.accepts_drop(id)),
            None => self
                .app
                .folders
                .fronts()
                .map(|(_, tab)| tab.id)
                .find(|&id| self.accepts_drop(id)),
        };
        for (place, current) in places.into_iter().zip(shown) {
            if drives_heading && place.icon == Icon::Drive {
                list = list.child(heading("Drives", p).mt(px(10.)));
                drives_heading = false;
            }
            let label = place.label();
            let hint = place.node.label();
            let node = place.node.clone();
            let mut line = entry(place.icon, place.name.clone(), current, p);
            if let Some(eject) = self.eject_button(&node, cx) {
                line = line.trail(eject);
            }
            let mut item = line
                .into_row()
                .tap(hint.clone(), cx, move |d: &mut Self| {
                    d.go_to_folder(node.clone(), None)
                })
                .button_label(label)
                .aria_selected(current);
            if let Some(key) = drop_key {
                item = view::receive(
                    item,
                    key,
                    view::Destination::Path(place.node.location()),
                    move |s| s.bg(p.selected),
                    cx,
                );
            }
            if let Some(slot) = place.pin {
                let owner = cx.entity_id();
                let drag = PinDrag {
                    owner,
                    slot,
                    node: place.node.clone(),
                };
                let target = place.node.clone();
                item = item
                    .context_menu(Menu::Pin(slot), cx)
                    .on_drag(drag, move |_, offset, _, cx| {
                        cx.new(|_| {
                            view::drag_label(place.name.to_string(), Icon::Bookmark, offset, p)
                        })
                    })
                    .drag_over::<PinDrag>(move |s, pin, _, _| {
                        if pin.owner != owner
                            || pin.slot == slot
                            || pin.node.host() != target.host()
                        {
                            return s;
                        }
                        let s = s.border_color(p.accent);
                        if pin.slot < slot {
                            s.border_b_2()
                        } else {
                            s.border_t_2()
                        }
                    })
                    .on_drop(cx.listener(move |d, pin: &PinDrag, _, cx| {
                        if pin.owner == owner {
                            d.move_pin(&pin.node, &place.node);
                            cx.notify();
                        }
                    }));
            }
            list = list.child(item.hint(hint, p));
        }
        list
    }

    fn places(&self, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let browsing = self.settings.is_none();
        let mut list = col()
            .id("places")
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .child(heading("Here", p))
            .child(self.shelf_folders(None, cx))
            .child(heading("Elsewhere", p).mt(px(10.)));

        for request in self.shelf_hosts() {
            let host = &request.host;
            let connected = self.app.pool.contains_key(host);
            let tab = self.app.folders.host_tab(host);
            let front = tab.is_some_and(|id| self.app.folders.is_front(id));
            let expandable = connected || tab.is_none();
            let expanded = expandable && self.view.expanded.get(host).copied().unwrap_or(connected);
            let current = browsing && front && !expanded;
            let (icon, name) = self.device(host);
            let mut item = entry(icon, name.clone(), current, p)
                .strong(connected)
                .quiet(!connected);
            if let Some(share) = self
                .app
                .folders
                .on_host(host)
                .filter_map(|tab| words::jobs::arriving(&self.app.jobs, &tab.node()?))
                .reduce(f32::max)
            {
                item = item.trail(word(format!("{}%", (share * 100.) as u32)).text_color(p.accent));
            }
            if expandable {
                let key = host.clone();
                let action = if expanded { "Hide" } else { "Show" };
                item = item.trail(
                    kit::control_face(kit::opener(expanded, p.ink_2), p)
                        .tap("disclose", cx, move |d: &mut Self| {
                            d.view.expanded.insert(key.clone(), !expanded);
                        })
                        .button_label(format!("{action} folders on {name}"))
                        .aria_expanded(expanded),
                );
            }
            let hint = request.address();
            let children = expanded.then(|| self.shelf_folders(Some(host), cx));
            let open = match tab {
                Some(id) => Action::Bring(id),
                None => Action::OpenIn(self.app.folders.connection_pane(), request),
            };
            list = list
                .child(
                    item.into_row()
                        .action(format!("host-{hint}"), cx, open)
                        .button_label(name)
                        .aria_selected(current)
                        .when_some(tab, |row, id| row.context_menu(Menu::Tab(id), cx))
                        .hint(hint, p),
                )
                .children(children);
        }
        list = list.child(
            entry(Icon::Plus, "Connect to server…", false, p)
                .into_row()
                .tap("connect-to-server", cx, Desktop::connect_to_server)
                .button_label("Connect to server"),
        );

        let app = &self.app;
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
                    .context_menu(Menu::RemovePair(i), cx),
                );
            }
        }
        list
    }
}
