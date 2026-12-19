//! Pane management has its own menu so it works from the connection page,
//! from a folded workspace, and without a file selection.
use super::*;

impl MenuList<'_, '_> {
    pub(super) fn pane_layout(&mut self, side: PaneId) {
        self.run(Icon::Sidebar, "Pane layout…", move |d| {
            d.leave_settings();
            d.open_menu(Menu::Panes(side), d.pane_anchor(side))
        });
    }
}

impl Desktop {
    pub(in crate::ui) fn prepare_split(&mut self) {
        self.leave_settings();
        self.close_fields();
        self.app.close_comparison();
        self.app.linked = None;
        self.view.zoom = false;
    }

    pub(in crate::ui) fn split_pane(&mut self, pane: PaneId, axis: Axis) {
        self.prepare_split();
        self.app.folders.split(pane, axis);
        self.refresh_picker();
    }

    pub(in crate::ui) fn cycle_pane(&mut self, reverse: bool) {
        let f = &self.app.folders;
        let next = if self.comparing() {
            f.other(f.active).unwrap_or(f.active)
        } else {
            f.cycle(reverse)
        };
        self.apply(Action::Focus(next));
    }

    pub(in crate::ui) fn pane_anchor(&self, pane: PaneId) -> Point<Pixels> {
        let r = self.layout.rect(pane);
        point(px(r.x + r.width - 34.), px(r.y + metric::TOOLBAR))
    }

    pub(super) fn pane_menu(&self, m: &mut MenuList, pane: PaneId) {
        let f = &self.app.folders;
        if f.multiple() {
            m.heading(self.tab_name(f.front(pane)));
        }
        let place = m.bound(Icon::Sidebar, "Place new pane…", Cmd::Place);
        m.add(place, move |d| d.start_placement(pane));
        m.bound_action(
            Icon::Plus,
            Cmd::NewTab.title(),
            Cmd::NewTab,
            Action::NewTab(pane),
        );
        m.pane(pane, Cmd::SplitRight, Icon::ArrowRight);
        m.pane(pane, Cmd::SplitDown, Icon::Downloads);
        if !f.multiple() {
            return;
        }
        m.gap();
        if self.view.zoom || !self.layout.compact {
            let name = if self.view.zoom {
                "Show all panes"
            } else {
                "Maximize pane"
            };
            m.named_pane(pane, Cmd::Zoom, Icon::Eye, name);
        }
        m.run(Icon::Swap, "Rotate split", move |d| {
            d.app.close_comparison();
            d.view.zoom = false;
            d.app.folders.tree.rotate(pane);
        });
        m.run(Icon::Sidebar, "Balance panes", |d| {
            d.app.close_comparison();
            d.app.folders.tree.balance();
        });
        m.run(Icon::Folder, "Merge panes into tabs", move |d| {
            d.app.close_comparison();
            d.close_fields();
            d.app.linked = None;
            d.app.folders.focus(pane);
            d.app.folders.join();
        });
        m.gap();
        m.heading("Go to pane");
        for (i, (p, tab)) in f.fronts().enumerate() {
            let name = format!("{}   {}", i + 1, self.tab_name(tab));
            let icon = if p == pane {
                Icon::Check
            } else if tab.is_here() {
                Icon::Laptop
            } else {
                Icon::Host
            };
            m.action(icon, name, Action::Bring(tab.id));
        }
    }

    /// Keep a keyboard send explicit when there are several possible targets.
    pub(super) fn destination_menu(&self, m: &mut MenuList, source: TabId) {
        let folders = &self.app.folders;
        let Some(from) = folders.side_of(source) else {
            return;
        };
        m.heading("Send to");
        let mut available = false;
        for (pane, tab) in folders.fronts() {
            let Some(to) = tab.node() else { continue };
            if pane == from
                || self.app.stage(tab.id) != Stage::Open
                || tab.folder.loading
                || self.searching(tab.id)
                || folders.front(from).shows(&to)
            {
                continue;
            }
            available = true;
            let name = words::paths::sentence(&self.app, &to);
            let target = tab.id;
            let icon = if tab.is_here() {
                Icon::Laptop
            } else {
                Icon::Host
            };
            m.run(icon, name, move |d| {
                if d.app.folders.is_front(source)
                    && d.app.folders.is_front(target)
                    && d.app.stage(target) == Stage::Open
                    && d.app.stage(source) == Stage::Open
                {
                    d.app.send_into(from, pane);
                }
            });
        }
        if !available {
            m.heading("Open a different destination folder first");
        }
    }
}
