//! The menus. Each has one scope: a file, a folder, several things, the folder in front,
//! its order, a tab, or both folders. Anything that is on or off carries a tick box, and
//! the action that sends is always first.
use super::*;
use crate::model::{Batch, Place};
use connect::form::{ServerForm, Service};
use engine::transfer::Node;
use explorer::{
    Kind, Location,
    folder::{Column, Mode},
};
use kit::cap;

struct MenuList<'a, 'b> {
    list: Div,
    cx: &'a Context<'b, Desktop>,
    p: Palette,
    count: usize,
}

impl<'a, 'b> MenuList<'a, 'b> {
    fn new(cx: &'a Context<'b, Desktop>, p: Palette) -> Self {
        Self {
            list: col().p(px(5.)),
            cx,
            p,
            count: 0,
        }
    }

    fn push(&mut self, item: impl IntoElement) {
        self.list.extend([item.into_any_element()]);
    }

    /// A little air between two groups of a menu. Never a line.
    fn gap(&mut self) {
        self.push(div().h(px(6.)).flex_none());
    }

    fn heading(&mut self, text: impl Into<SharedString>) {
        self.push(caption(text, self.p).px(px(8.)).py(px(5.)).flex_none());
    }

    /// The name of what a menu is about, with a quieter line under it.
    fn title(&mut self, name: impl Into<SharedString>, under: impl Into<SharedString>) {
        let under = under.into();
        self.push(
            col()
                .px(px(8.))
                .pt(px(5.))
                .pb(px(6.))
                .flex_none()
                .child(label(name).font_weight(STRONG))
                .when(!under.is_empty(), |c| c.child(detail(under, self.p.ink_3))),
        );
    }

    fn item(&mut self, icon: Icon, name: impl Into<SharedString>, shortcut: &str) -> Div {
        let p = self.p;
        self.count += 1;
        let danger = icon == Icon::Trash && !shortcut.contains("soft");
        let mut line = row()
            .h(px(metric::ROW))
            .flex_none()
            .rounded(px(7.))
            .px(px(6.))
            .gap(px(6.))
            .hover(move |s| s.bg(p.hover))
            .child(glyph(icon, if danger { p.danger } else { p.ink_2 }))
            .child(
                label(name)
                    .flex_1()
                    .when(danger, |s| s.text_color(p.danger)),
            );
        for key in shortcut.split_whitespace().filter(|key| *key != "soft") {
            line = line.child(cap(
                if cfg!(target_os = "macos") && key == "Ctrl" {
                    "⌘"
                } else {
                    key
                },
                p,
            ))
        }
        line
    }

    /// The first item of a menu that sends: drawn stronger than the rest.
    fn send(&mut self, icon: Icon, name: impl Into<SharedString>, action: Action) {
        let item = self.item(icon, name, "Ctrl ↵").font_weight(STRONG);
        self.add(item, move |d| d.apply(action.clone()))
    }

    fn add(&mut self, line: Div, handler: impl Fn(&mut Desktop) + 'static) {
        self.push(
            line.tap(("command", self.count), self.cx, move |d: &mut Desktop| {
                d.menu = None;
                handler(d);
            }),
        );
    }

    fn action(&mut self, icon: Icon, name: impl Into<SharedString>, keys: &str, a: Action) {
        let item = self.item(icon, name, keys);
        self.add(item, move |d| d.apply(a.clone()))
    }

    fn run(
        &mut self,
        icon: Icon,
        name: impl Into<SharedString>,
        keys: &str,
        f: impl Fn(&mut Desktop) + 'static,
    ) {
        let item = self.item(icon, name, keys);
        self.add(item, f)
    }

    fn ask(&mut self, icon: Icon, name: &'static str, keys: &str, dialog: Dialog, prompt: String) {
        let item = self.item(icon, name, keys);
        self.add(item, move |d| d.ask(dialog.clone(), prompt.clone()))
    }

    fn copy(&mut self, name: &'static str, keys: &str, value: String) {
        let item = self.item(Icon::Copy, name, keys);
        self.push(
            item.id(("copy", self.count))
                .cursor_pointer()
                .on_click(self.cx.listener(move |d, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                    d.menu = None;
                    cx.notify()
                })),
        );
    }

    /// Something that is on or off. The menu stays open, so several can be changed.
    fn toggle(
        &mut self,
        name: impl Into<SharedString>,
        keys: &str,
        on: bool,
        f: impl Fn(&mut Desktop) + 'static,
    ) {
        let p = self.p;
        self.count += 1;
        let mut line = row()
            .h(px(metric::ROW))
            .flex_none()
            .gap(px(10.))
            .px(px(10.))
            .rounded(px(7.))
            .hover(move |s| s.bg(p.hover))
            .child(tick(on, false, p))
            .child(label(name).flex_1());
        for key in keys.split_whitespace() {
            line = line.child(cap(
                if cfg!(target_os = "macos") && key == "Ctrl" {
                    "⌘"
                } else {
                    key
                },
                p,
            ))
        }
        self.push(line.tap(("toggle", self.count), self.cx, f));
    }
}

/// How wide a menu is.
fn width_of(menu: Menu) -> f32 {
    match menu {
        Menu::Protocols(_) => 174.,
        Menu::Tabs(_) | Menu::Beside(..) | Menu::Past(_) | Menu::Order(_) => 232.,
        _ => 262.,
    }
}

impl Desktop {
    pub(super) fn popup(&self, menu: Menu, pos: Point<Pixels>, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let app = &self.app;
        let mut m = MenuList::new(cx, p);
        let width = width_of(menu);
        match menu {
            Menu::Transfers => {
                m.action(
                    Icon::Close,
                    "Stop everything that is crossing",
                    "",
                    Action::Batch(Batch::Cancel),
                );
            }
            Menu::Protocols(index) => {
                for (i, service) in Service::ALL.into_iter().enumerate() {
                    m.push(
                        row()
                            .h(px(metric::ROW))
                            .flex_none()
                            .rounded(px(7.))
                            .px(px(10.))
                            .when(index == i, |s| s.bg(p.pill))
                            .hover(move |s| s.bg(p.hover))
                            .child(service.name())
                            .id(service.name())
                            .cursor_pointer()
                            .on_click(
                                cx.listener(move |d, _, w, cx| ServerForm::open(service, d, w, cx)),
                            ),
                    );
                }
            }
            Menu::Tab(id) => self.tab_menu(&mut m, id),
            Menu::Tabs(side) => {
                m.heading("Also open on this side");
                let front = app.folders.front(side).id;
                for tab in app.folders.stack(side).filter(|tab| tab.id != front) {
                    let name = match (&tab.place, tab.host()) {
                        (Place::Here, _) => tab.folder.path.leaf(),
                        (_, Some(host)) => format!(
                            "{}  {}",
                            words::paths::host_label(&app.book, host),
                            tab.folder.path.leaf()
                        ),
                        _ => "Elsewhere".into(),
                    };
                    let icon = if tab.is_here() {
                        Icon::Laptop
                    } else {
                        Icon::Host
                    };
                    m.action(icon, name, "", Action::Bring(tab.id));
                }
            }
            Menu::Beside(side, step) => self.beside_menu(&mut m, side, step),
            Menu::Past(side) => {
                let pane = app.pane(side);
                m.heading("Where this folder has been");
                let home = pane.home.label();
                let mut seen = Vec::new();
                for at in pane.back.iter().rev() {
                    if seen.contains(&at) || seen.len() == 12 {
                        continue;
                    }
                    seen.push(at);
                    m.action(
                        Icon::Clock,
                        words::paths::shorten(&at.label(), &home),
                        "",
                        Action::Navigate(side, at.clone()),
                    );
                }
                if seen.is_empty() {
                    m.push(detail("Nowhere else yet.", p.ink_3).px(px(8.)).pb(px(6.)));
                }
            }
            Menu::Order(side) => {
                let pane = app.pane(side);
                for (column, name) in [
                    (Column::Name, "Name"),
                    (Column::Size, "Size"),
                    (Column::Modified, "Modified"),
                    (Column::Kind, "Kind"),
                ] {
                    m.toggle(name, "", pane.column == column, move |d| {
                        if d.app.pane(side).column != column {
                            d.apply(Action::Sort(side, column))
                        }
                    });
                }
                m.gap();
                let (up, down) = match pane.column {
                    Column::Size => ("Smallest first", "Largest first"),
                    Column::Modified => ("Oldest first", "Newest first"),
                    _ => ("A to Z", "Z to A"),
                };
                m.toggle(up, "", !pane.descending, move |d| {
                    d.apply(Action::Descending(side, false))
                });
                m.toggle(down, "", pane.descending, move |d| {
                    d.apply(Action::Descending(side, true))
                });
            }
            Menu::Pair => self.pair_menu(&mut m),
            Menu::RemovePair(i) => {
                if let Some(pair) = app.book.pairs.get(i) {
                    m.action(
                        Icon::Bookmark,
                        "Forget this pair",
                        "",
                        Action::Forget(pair.clone()),
                    )
                }
            }
            Menu::File(side, row) => self.file_menu(&mut m, side, row),
            Menu::Folder(side) => self.folder_menu(&mut m, side),
        }
        let rightward = matches!(menu, Menu::Folder(_) | Menu::Tabs(_) | Menu::Transfers);
        let x = (f32::from(pos.x) - if rightward { width - 20. } else { 12. })
            .clamp(8., (self.layout.width - width - 8.).max(8.));
        let y = f32::from(pos.y);
        let below = y < self.layout.height * 0.52;
        let edge = if y < 40. {
            42.
        } else if below {
            y + 4.
        } else {
            self.layout.height - y + 5.
        };
        let popup = surface(p)
            .absolute()
            .left(px(x))
            .w(px(width))
            .when(below, |r| r.top(px(edge)))
            .when(!below, |r| r.bottom(px(edge)))
            .child(
                div()
                    .id("menu-items")
                    .max_h(px((self.layout.height - edge - 10.).max(80.)))
                    .overflow_y_scroll()
                    .child(m.list),
            )
            .on_mouse_down_out(cx.listener(|d, _, _, cx| {
                d.menu = None;
                cx.notify()
            }));
        div().absolute().inset_0().occlude().child(popup)
    }

    /// Open the menu of the folders beside one part of a path, reading them if need be.
    pub(super) fn open_beside(&mut self, side: Side, step: usize, at: Point<Pixels>) {
        self.open_menu(Menu::Beside(side, step), at);
        let pane = self.app.pane(side);
        let steps = words::crumbs::trail(&pane.path, &pane.home);
        if let Some(parent) = steps.get(step).and_then(|s| s.location.parent()) {
            self.app.read_beside(side, parent);
        }
    }

    fn beside_menu(&self, m: &mut MenuList, side: Side, step: usize) {
        let p = self.palette;
        let pane = self.app.pane(side);
        let steps = words::crumbs::trail(&pane.path, &pane.home);
        let Some(crumb) = steps.get(step) else { return };
        let Some(parent) = crumb.location.parent() else {
            m.push(
                detail("Nothing is beside the top.", p.ink_3)
                    .px(px(8.))
                    .py(px(6.)),
            );
            return;
        };
        m.heading(format!(
            "In {}",
            words::paths::shorten(&parent.label(), &pane.home.label())
        ));
        match pane.branch(&parent) {
            Some(explorer::folder::Branch::Ready(entries)) => {
                let current = crumb.location.leaf();
                for index in pane.ordered(entries) {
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
            Some(explorer::folder::Branch::Failed(why)) => {
                m.push(detail(why.clone(), p.ink_3).px(px(8.)).pb(px(6.)))
            }
            _ => m.push(detail("Reading…", p.ink_3).px(px(8.)).pb(px(6.))),
        }
    }

    /// What a tab is about: its place, and what can be done with the tab itself.
    fn tab_menu(&self, m: &mut MenuList, id: TabId) {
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
                    .filter(|d| d != host)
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
        if tab.place != Place::Asking {
            m.action(Icon::GoTo, "Move across the seam", "", Action::Cross(id));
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
                        item = item.child(glyph(Icon::Check, self.palette.ink_2).size(px(17.)))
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
        m.action(Icon::Close, "Close", "Ctrl W", Action::CloseTab(id));
        if app.folders.count(side) > 1 {
            m.action(Icon::Close, "Close the others", "", Action::CloseOthers(id));
        }
    }

    /// Both folders: what they have to do with each other.
    fn pair_menu(&self, m: &mut MenuList) {
        let app = &self.app;
        let name = |side: Side| {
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
        m.heading(format!("{} and {}", name(Side::Left), name(Side::Right)));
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

    /// The folder in front: new things in it, how it is laid out, what it shows.
    fn folder_menu(&self, m: &mut MenuList, side: Side) {
        let app = &self.app;
        let tab = app.folders.front(side);
        let id = tab.id;
        let pane = &tab.folder;
        if self.comparing() {
            m.action(Icon::Close, "Stop comparing", "Esc", Action::CloseCompare);
            m.gap();
            m.toggle("Hidden files", "Ctrl H", pane.show_hidden, move |d| {
                d.apply(Action::ToggleHidden(side))
            });
            return;
        }
        let writable = app.stage(id) == Stage::Open;
        if writable {
            m.run(Icon::NewFolder, "New folder…", "Ctrl ⇧ N", move |d| {
                d.view.name(id, Naming::NewFolder)
            });
            m.run(Icon::Plus, "New file…", "Ctrl N", move |d| {
                d.view.name(id, Naming::NewFile)
            });
            let waiting = app.pasteable();
            let paste = if waiting > 0 {
                format!("Paste {waiting} here")
            } else {
                "Paste here".to_owned()
            };
            m.action(Icon::Clipboard, paste, "Ctrl V", Action::Paste(side));
        }
        m.action(Icon::Refresh, "Refresh", "Ctrl R", Action::Refresh(side));
        m.run(Icon::GoTo, "Go to folder…", "Ctrl L", move |d| {
            let path = d.app.pane(side).path.label();
            d.app.folders.active = side;
            d.view.open_path(side, path)
        });
        m.run(Icon::Search, "Filter…", "Ctrl F", move |d| d.filter(side));
        m.ask(
            Icon::Search,
            "Look below…",
            "Ctrl ⇧ F",
            Dialog::Find(side),
            String::new(),
        );
        m.copy("Copy this folder’s path", "", pane.path.label());
        if let Location::Local(path) = &pane.path {
            m.action(
                Icon::Open,
                "Show in the file manager",
                "",
                Action::ShowInSystem(path.clone()),
            );
            let kept = app.preferences.kept.contains(path);
            let path = path.clone();
            m.run(
                Icon::Bookmark,
                if kept {
                    "Take off the shelf"
                } else {
                    "Keep on the shelf"
                },
                "",
                move |d| d.keep(path.clone(), !kept),
            );
        }
        m.gap();
        m.heading("View");
        for (index, mode) in Mode::ALL.into_iter().enumerate() {
            let keys = format!("Ctrl {}", index + 1);
            m.toggle(mode.label(), &keys, pane.mode() == mode, move |d| {
                d.apply(Action::Layout(side, mode))
            });
        }
        m.gap();
        m.heading("Show");
        m.toggle("Hidden files", "Ctrl H", pane.show_hidden, move |d| {
            d.apply(Action::ToggleHidden(side))
        });
        let first = pane.folders_first;
        m.toggle("Folders first", "", first, move |d| {
            d.apply(Action::FoldersFirst(side, !first))
        });
        m.toggle("Kind column", "", app.preferences.kind_column, |d| {
            let prefs = &mut d.app.preferences;
            prefs.kind_column = !prefs.kind_column;
            prefs.save();
        });
        m.toggle(
            "Permissions column",
            "",
            app.preferences.permissions_column,
            |d| {
                let prefs = &mut d.app.preferences;
                prefs.permissions_column = !prefs.permissions_column;
                prefs.save();
            },
        );
    }

    /// What the selection can have done to it, from the row that was clicked.
    fn file_menu(&self, m: &mut MenuList, side: Side, row: usize) {
        let app = &self.app;
        let tab = app.folders.front(side);
        let id = tab.id;
        let pane = &tab.folder;
        if row >= pane.rows() || self.comparing() {
            return;
        }
        let entry = pane.at(row);
        let count = pane.selected.len().max(1);
        let several = count > 1;
        let across = side.opposite();
        let here = tab.is_here();
        let Some(node) = self.node_of(id, row) else {
            return;
        };
        if several {
            let bytes = pane.selected_bytes();
            m.heading(if bytes > 0 {
                format!("{count} items, {}", kit::format::bytes(bytes))
            } else {
                format!("{count} items")
            });
        }
        // Sending comes first, and says where to.
        if app.listing(across) {
            let other = app.folders.front(across);
            let verb = match (here, other.is_here()) {
                (true, false) => "Upload",
                (false, true) => "Download",
                _ => "Copy",
            };
            let to = self.receivers(side);
            let what = if several {
                format!("{verb} {count} to {to}")
            } else {
                format!("{verb} to {to}")
            };
            let icon = if side == Side::Left {
                Icon::ArrowRight
            } else {
                Icon::ArrowLeft
            };
            m.send(icon, what, Action::Send(side));
        }
        if !several {
            m.action(Icon::Open, "Open", "↵", Action::Open(side, row));
            if entry.kind == Kind::Folder {
                let to = pane.location(row);
                let (behind, over) = match (&tab.place, &to) {
                    (Place::Here, Location::Local(path)) => (
                        Action::OpenHere(side, path.clone()),
                        Action::OpenHere(across, path.clone()),
                    ),
                    (Place::Host(host), Location::Remote(path)) => {
                        let request = engine::address::Request {
                            host: host.clone(),
                            path: Some(path.clone()),
                            ..Default::default()
                        };
                        (
                            Action::OpenIn(side, request.clone()),
                            Action::OpenIn(across, request),
                        )
                    }
                    _ => return,
                };
                m.run(Icon::Plus, "Open behind", "", move |d| {
                    // The new tab stands behind: this folder stays in front.
                    d.apply(behind.clone());
                    d.apply(Action::Bring(id));
                });
                m.action(Icon::GoTo, "Open across the seam", "", over);
            } else if entry.kind == Kind::File {
                m.action(Icon::Eye, "Preview", "Space", Action::Preview(side, row));
                let editor = app
                    .book
                    .editor
                    .as_deref()
                    .and_then(|command| command.split_whitespace().next())
                    .and_then(|path| path.rsplit(['/', '\\']).next())
                    .map_or("your editor".to_owned(), str::to_owned);
                m.action(
                    Icon::Rename,
                    format!("Edit in {editor}"),
                    "Ctrl E",
                    Action::EditFile(node.clone()),
                );
            }
        }
        m.gap();
        if several {
            if let Some(items) = self.chosen(side) {
                let rename = m.item(Icon::Rename, format!("Rename {count}…"), "F2");
                m.add(rename, move |d| d.ask(Dialog::Rename(items.clone()), ""));
            }
        } else if pane.depth(row) == 0 {
            let name = entry.name.clone();
            m.run(Icon::Rename, "Rename…", "F2", move |d| {
                d.view.name(id, Naming::Rename(name.clone()))
            });
        }
        if !several && pane.depth(row) == 0 {
            m.action(Icon::Copy, "Duplicate", "Ctrl D", Action::Duplicate(side));
        }
        m.action(Icon::Clipboard, "Copy", "Ctrl C", Action::Copy(side, false));
        m.run(Icon::Clipboard, "Cut", "Ctrl X", move |d| d.cut(side));
        if !here {
            m.action(
                Icon::Copy,
                "Copy for the file manager",
                "",
                Action::Copy(side, true),
            );
        }
        if !several {
            m.copy("Copy path", "Ctrl ⇧ C", pane.location(row).label());
            if entry.kind == Kind::Folder
                && let Node::Local(path) = &node
            {
                let kept = app.preferences.kept.contains(path);
                let path = path.clone();
                m.run(
                    Icon::Bookmark,
                    if kept {
                        "Take off the shelf"
                    } else {
                        "Keep on the shelf"
                    },
                    "",
                    move |d| d.keep(path.clone(), !kept),
                );
            }
        }
        m.gap();
        if let Some(items) = self.chosen(side) {
            let info = m.item(Icon::Sliders, "Info and permissions", "Ctrl I");
            let shown = items.clone();
            m.add(info, move |d| d.open_info(shown.clone()));
            let to_trash = here && app.preferences.trash;
            let (name, keys) = match (to_trash, several) {
                (true, true) => (format!("Move {count} to Trash"), "soft Del"),
                (true, false) => ("Move to Trash".to_owned(), "soft Del"),
                (false, true) => (format!("Delete {count}…"), "Del"),
                (false, false) => ("Delete…".to_owned(), "Del"),
            };
            let remove = m.item(Icon::Trash, name, keys);
            m.add(remove, move |d| d.remove(side, items.clone()));
        }
    }

    /// Keep a folder of this computer on the shelf, or take it off.
    fn keep(&mut self, path: std::path::PathBuf, on: bool) {
        let prefs = &mut self.app.preferences;
        prefs.kept.retain(|kept| kept != &path);
        if on {
            prefs.kept.push(path);
        }
        prefs.save();
        self.view.places = words::places::all(&self.app.preferences.kept);
    }

    /// Cut the selection: it is drawn fainter until it is pasted somewhere.
    pub(super) fn cut(&mut self, side: Side) {
        self.view.cut = self.app.cut(side);
    }

    /// Turn a side's tab into its filter field.
    pub(super) fn filter(&mut self, side: Side) {
        if let Some(other) = self.view.filter.filter(|&other| other != side) {
            self.clear_filter(other);
        }
        self.app.folders.active = side;
        self.view.open_filter(side);
    }

    /// Remove the selection: to the trash when it can go there, otherwise after asking.
    pub(super) fn remove(&mut self, side: Side, items: std::sync::Arc<crate::model::Selection>) {
        let here = items.root.host().is_none();
        if here && self.app.preferences.trash {
            let kinds: Vec<Kind> = self.app.pane(side).selection().map(|e| e.kind).collect();
            self.app.remove(&items, &kinds, true);
            self.app.notice = None;
            self.binned = Some(std::time::Instant::now());
        } else {
            self.ask(Dialog::Delete(items), "");
        }
    }

    pub(super) fn settings(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let mut m = MenuList::new(cx, p);
        let app = &self.app;
        let prefs = &app.preferences;
        m.heading("Looks");
        let mut choices = row().h(px(30.)).flex_none().px(px(5.)).gap(px(3.));
        for (text, mode) in [
            ("System", None),
            ("Light", Some(false)),
            ("Dark", Some(true)),
        ] {
            let tab =
                button(text, p).when(prefs.dark == mode, |s| s.bg(p.pill).font_weight(STRONG));
            choices = choices.child(tab.tap(text, cx, move |d: &mut Self| {
                d.app.preferences.dark = mode;
                d.app.preferences.save()
            }))
        }
        m.push(choices);
        m.toggle("Reduce motion", "", prefs.reduce_motion, |d| {
            let v = &mut d.app.preferences;
            v.reduce_motion = !v.reduce_motion;
            v.save();
        });
        m.gap();
        m.heading("Folders");
        m.toggle("Folders first", "", prefs.folders_first, |d| {
            let v = &mut d.app.preferences;
            v.folders_first = !v.folders_first;
            v.save();
        });
        m.toggle(
            "Show hidden files in new folders",
            "",
            prefs.show_hidden,
            |d| {
                let v = &mut d.app.preferences;
                v.show_hidden = !v.show_hidden;
                v.save();
            },
        );
        m.toggle("Deleting here goes to the Trash", "", prefs.trash, |d| {
            let v = &mut d.app.preferences;
            v.trash = !v.trash;
            v.save();
        });
        m.toggle("Remember where I have been", "", !app.book.private, |d| {
            d.apply(Action::TogglePrivacy)
        });
        m.gap();
        m.heading("Sending");
        m.toggle(
            "Check each file after it arrives",
            "",
            prefs.verify_copies,
            |d| {
                let v = &mut d.app.preferences;
                v.verify_copies = !v.verify_copies;
                v.save();
            },
        );
        let speed = if prefs.bandwidth_kib == 0 {
            "As fast as it goes".to_owned()
        } else {
            format!("At most {} KiB a second", prefs.bandwidth_kib)
        };
        let limit = m.item(Icon::Stepper, speed, "");
        let now = prefs.bandwidth_kib.to_string();
        m.add(limit, move |d| d.ask(Dialog::Bandwidth, now.clone()));
        m.gap();
        m.heading("Elsewhere");
        let editor = app.book.editor.clone().unwrap_or_default();
        let shown = editor
            .split_whitespace()
            .next()
            .and_then(|path| path.rsplit(['/', '\\']).next())
            .map_or("System default".to_owned(), str::to_owned);
        let item = m
            .item(Icon::Rename, "Text editor", "")
            .child(detail(shown, p.ink_3));
        m.add(item, move |d| d.ask(Dialog::Editor, editor.clone()));
        if !app.edits.is_empty() {
            m.ask(
                Icon::Documents,
                "Files open in your editor…",
                "",
                Dialog::Edits,
                String::new(),
            )
        }
        m.ask(Icon::Bookmark, "Sites…", "", Dialog::Sites, String::new());
        m.toggle(
            "Always use the system’s OpenSSH",
            "",
            prefs.system_ssh,
            |d| {
                let v = &mut d.app.preferences;
                v.system_ssh = !v.system_ssh;
                v.save();
            },
        );
        m.toggle("Look for tailnet devices", "", self.view.tailnet, |d| {
            d.apply(if d.view.tailnet {
                Action::ForgetDevices
            } else {
                Action::LoadDevices
            })
        });
        m.action(
            Icon::Refresh,
            "Read SSH config again",
            "",
            Action::ReloadHosts,
        );
        if !app.book.recent.is_empty() || !app.jobs.is_empty() {
            m.action(
                Icon::Trash,
                "Forget recent places",
                "soft",
                Action::ClearHistory,
            )
        }
        m.gap();
        m.ask(Icon::Search, "Keys…", "?", Dialog::Keys, String::new());
        m.list
    }

    /// Keys that work on the menu of protocols while it is open.
    pub(super) fn protocols_key(
        &mut self,
        index: usize,
        key: &str,
        held: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((_, pos)) = self.menu else {
            return false;
        };
        let count = Service::ALL.len();
        match key {
            "escape" | "tab" => self.menu = None,
            "up" => self.menu = Some((Menu::Protocols((index + count - 1) % count), pos)),
            "down" => self.menu = Some((Menu::Protocols((index + 1) % count), pos)),
            "enter" if !held => ServerForm::open(Service::ALL[index], self, w, cx),
            _ => return false,
        }
        true
    }
}
