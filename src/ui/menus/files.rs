//! The menus about what is in a folder: the folder in front itself, and a file or
//! several chosen in it.
use super::*;

impl MenuList<'_, '_> {
    fn hidden_files(&mut self, side: PaneId, shown: bool) {
        self.toggle("Hidden files", Some(Cmd::Hidden), shown, move |d| {
            d.apply(Action::ToggleHidden(side))
        });
    }
}

impl Desktop {
    /// The rail shares folder commands with the background context menu.
    /// Path actions already have a home in the location's disclosure.
    pub(super) fn more_menu(&self, m: &mut MenuList, side: PaneId) {
        let id = self.app.folders.front(side).id;
        if matches!(self.app.stage(id), Stage::Open | Stage::Lost) {
            self.folder_commands(m, side);
            m.gap();
        }
        if !self.view.shelf {
            m.run(Icon::Host, "Connect to server…", Desktop::connect_to_server);
        }
        m.run(Icon::Trash, "Trash…", move |d| {
            d.open_menu(Menu::Trash(0), d.pane_anchor(side))
        });
        m.pane_layout(side);
        let jobs = self.transfer_badge();
        let mut transfers = m.item(Icon::Transfers, "Transfers");
        if jobs > 0 {
            transfers = transfers
                .glyph(Icon::Transfers, self.palette.accent)
                .trail(word(jobs.to_string()).text_color(self.palette.accent));
        }
        m.add(m.shortcut(transfers, Cmd::Transfers), |d| {
            d.view.transfers = true
        });
        if !self.view.shelf {
            self.settings_command(m);
        }
    }

    pub(super) fn folder_menu(&self, m: &mut MenuList, side: PaneId) {
        self.folder_commands(m, side);
        if self.comparing() {
            return;
        }
        let pane = self.app.pane(side);
        m.gap();
        m.named_pane(side, Cmd::GoTo, Icon::GoTo, "Go to folder…");
        m.copy("Copy this folder’s path", None, pane.path.label());
        if let Location::Local(path) = &pane.path {
            m.action(
                Icon::Open,
                "Show in the file manager",
                Action::ShowInSystem(path.clone()),
            );
        }
        if let Some(node) = self.app.node(side) {
            self.bookmark_command(m, node);
        }
    }

    pub(super) fn bookmark_command(&self, m: &mut MenuList, node: Node) {
        let pins: Vec<_> = self
            .app
            .preferences
            .pins()
            .filter(|pin| pin.host() == node.host())
            .collect();
        let title = if let Some(at) = pins.iter().position(|pin| *pin == node) {
            for (icon, label, index) in [
                (Icon::SortUp, "Move pin up", at.wrapping_sub(1)),
                (Icon::SortDown, "Move pin down", at + 1),
            ] {
                if let Some(to) = pins.get(index).cloned() {
                    let from = node.clone();
                    m.run(icon, label, move |d| d.move_pin(&from, &to));
                }
            }
            "Unpin from sidebar"
        } else {
            "Pin to sidebar"
        };
        m.run(Icon::Bookmark, title, move |d| {
            let prefs = &mut d.app.preferences;
            match &node {
                Node::Local(path) => {
                    toggle_pin(&mut prefs.kept, path);
                    d.view.places = words::places::all(&prefs.kept);
                }
                Node::Remote(..) => toggle_pin(&mut prefs.remote_pins, &node),
            }
            prefs.save();
        });
    }

    fn folder_commands(&self, m: &mut MenuList, side: PaneId) {
        let app = &self.app;
        let tab = app.folders.front(side);
        let id = tab.id;
        let pane = &tab.folder;
        if self.comparing() {
            m.stop_comparing();
            m.gap();
            m.hidden_files(side, pane.show_hidden);
            return;
        }
        for (redo, cmd, icon) in [
            (false, Cmd::Undo, Icon::Back),
            (true, Cmd::Redo, Icon::Forward),
        ] {
            if let Some(action) = app.changes.label(redo) {
                m.named_pane(side, cmd, icon, format!("{} {action}", cmd.title()));
            }
        }
        let writable = app.stage(id) == Stage::Open;
        if writable {
            m.named_pane(side, Cmd::NewFolder, Icon::NewFolder, "New folder…");
            m.named_pane(side, Cmd::NewFile, Icon::Plus, "New file…");
            let waiting = app.pasteable();
            let destination = pane
                .insertion_parent()
                .map(|row| format!("into {}", pane.at(row).name))
                .unwrap_or_else(|| "here".into());
            let paste = if waiting > 0 {
                format!("Paste {waiting} {destination}")
            } else {
                format!("Paste {destination}")
            };
            m.named_pane(side, Cmd::Paste, Icon::Clipboard, paste);
            m.gap();
        }
        m.pane(side, Cmd::Refresh, Icon::Refresh);
        m.named_pane(side, Cmd::Filter, Icon::Search, "Filter this folder…");
        m.named_pane(side, Cmd::Find, Icon::Search, "Search subfolders…");
        if app.listing(side) && app.folders.other(side).is_some_and(|p| app.listing(p)) {
            let at = self.layout.toolbar_anchor(side);
            m.run(Icon::Swap, "Both folders…", move |d| {
                d.app.folders.focus(side);
                d.open_menu(Menu::Pair, at)
            });
        }
    }

    pub(super) fn view_menu(&self, m: &mut MenuList, side: PaneId) {
        let app = &self.app;
        let pane = app.pane(side);
        m.heading("View");
        for (cmd, mode) in keyboard::VIEW_MODES {
            m.toggle(mode.label(), Some(cmd), pane.mode() == mode, move |d| {
                d.menu = None;
                d.apply(Action::Layout(side, mode))
            });
        }
        m.gap();
        m.heading("Show");
        m.hidden_files(side, pane.show_hidden);
        let first = pane.folders_first;
        m.toggle("Folders first", None, first, move |d| {
            d.apply(Action::FoldersFirst(side, !first))
        });
        if !matches!(pane.mode(), Mode::List | Mode::Tree) {
            return;
        }
        m.toggle("Kind column", None, app.preferences.kind_column, |d| {
            d.app.preferences.flip(|p| &mut p.kind_column);
        });
        m.toggle(
            "Permissions column",
            None,
            app.preferences.permissions_column,
            |d| {
                d.app.preferences.flip(|p| &mut p.permissions_column);
            },
        );
    }

    /// What the selection can have done to it, from the row that was clicked.
    pub(super) fn file_menu(&self, m: &mut MenuList, side: PaneId, row: usize) {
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
        let across = app.folders.other(side).unwrap_or(side);
        let here = tab.is_here();
        let Some(node) = tab.row_node(row) else {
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
        // Open is the same safe default as Return and double-click.
        if let Node::Local(file) = &node
            && entry.kind == Kind::File
            && !several
        {
            let file = file.clone();
            let open = self
                .apps
                .name(&file)
                .map_or_else(|| "Open".to_owned(), |app| format!("Open in {app}"));
            let target = file.clone();
            m.add(m.bound(Icon::Open, open, Cmd::Open), move |d| {
                d.app.open_local(target.clone())
            });
            self.open_with_item(m, file.clone());
            #[cfg(unix)]
            if entry.permissions.is_some_and(|bits| bits & 0o111 != 0) {
                m.run(Icon::Host, "Run in Terminal", move |d| {
                    d.app.run_in_terminal(file.clone())
                });
            }
        } else if !several {
            m.bound_action(Icon::Open, "Open", Cmd::Open, Action::Open(side, row));
            if entry.is_application(here) {
                m.action(
                    Icon::Folder,
                    "Show package contents",
                    Action::Navigate(side, pane.location(row)),
                );
            }
        }
        if app.folders.pane_count() > 2 {
            m.bound_action(Icon::Transfers, "Send to…", Cmd::Send, Action::Send(side));
        } else if let Some(verb) = self.send_verb(side) {
            let to = self.receivers(side);
            let what = if several {
                format!("{verb} {count} to {to}")
            } else {
                format!("{verb} to {to}")
            };
            let icon = if app.folders.side(side) == Side::Left {
                Icon::ArrowRight
            } else {
                Icon::ArrowLeft
            };
            m.bound_action(icon, what, Cmd::Send, Action::Send(side));
        }
        if !several {
            if entry.kind == Kind::Folder {
                let behind = Action::open_folder(side, node.clone());
                m.run(Icon::Plus, "Open in background tab", move |d| {
                    // The new tab stands behind: this folder stays in front.
                    d.apply(behind.clone());
                    d.apply(Action::Bring(id));
                });
                if across != side {
                    m.action(
                        Icon::GoTo,
                        "Open in other pane",
                        Action::open_folder(across, node.clone()),
                    );
                } else {
                    let folder = node.clone();
                    m.run(Icon::GoTo, "Open in new pane", move |d| {
                        d.prepare_split();
                        let other = d.app.folders.split(side, Axis::Columns);
                        d.apply(Action::open_folder(other, folder.clone()));
                    });
                }
            } else if entry.kind == Kind::File {
                if here {
                    m.bound_action(
                        Icon::Eye,
                        "Preview",
                        Cmd::Preview,
                        Action::Preview(side, row),
                    );
                }
                let editor = app
                    .book
                    .editor
                    .as_deref()
                    .and_then(|command| command.split_whitespace().next())
                    .and_then(|path| path.rsplit(['/', '\\']).next())
                    .unwrap_or("your editor");
                m.bound_action(
                    Icon::Rename,
                    format!("Edit in {editor}"),
                    Cmd::Edit,
                    Action::EditFile(node.clone()),
                );
            }
        }
        m.gap();
        let selection = self.chosen(side);
        if several {
            if let Some(items) = selection.clone() {
                let rename = m.bound(Icon::Rename, format!("Rename {count}…"), Cmd::Rename);
                m.add(rename, move |d| d.ask(Dialog::Rename(items.clone()), ""));
            }
        } else {
            m.add(m.bound(Icon::Rename, "Rename…", Cmd::Rename), move |d| {
                d.rename(side, row)
            });
            m.pane(side, Cmd::Duplicate, Icon::Copy);
        }
        m.pane(side, Cmd::Copy, Icon::Clipboard);
        m.pane(side, Cmd::Cut, Icon::Clipboard);
        if !here {
            m.action(
                Icon::Copy,
                "Copy for the file manager",
                Action::Copy(side, true),
            );
        }
        if !several {
            m.copy("Copy path", Some(Cmd::CopyPath), pane.location(row).label());
            if entry.kind == Kind::Folder {
                self.bookmark_command(m, node);
            }
        }
        m.gap();
        if let Some(items) = selection {
            let info = m.bound(Icon::Sliders, Cmd::Info.title(), Cmd::Info);
            let shown = items.clone();
            m.add(info, move |d| d.open_info(shown.clone()));
            let to_trash = here && app.preferences.trash;
            let name = match (to_trash, several) {
                (true, true) => format!("Move {count} to Trash"),
                (true, false) => "Move to Trash".to_owned(),
                (false, true) => format!("Delete {count}…"),
                (false, false) => "Delete…".to_owned(),
            };
            let remove = if to_trash {
                m.bound(Icon::Trash, name, Cmd::Delete)
            } else {
                let p = self.palette;
                let line = kit::line(p)
                    .glyph(Icon::Trash, p.danger)
                    .name(name)
                    .ink(p.danger);
                m.shortcut(line, Cmd::Delete)
            };
            m.add(remove, move |d| d.remove(items.clone()));
        }
    }

    /// Turn a side's tab into its filter field.
    pub(in crate::ui) fn filter(&mut self, side: PaneId) {
        self.close_search(side);
        if let Some((other, RailField::Filter)) = self.view.rail
            && other != side
        {
            self.clear_filter(other);
        }
        self.app.folders.focus(side);
        self.view.edit_rail(side, RailField::Filter, String::new());
    }

    /// Remove the selection: to the trash when it can go there, otherwise after asking.
    pub(in crate::ui) fn remove(&mut self, items: std::sync::Arc<crate::model::Selection>) {
        let here = items.root.host().is_none();
        if here && self.app.preferences.trash {
            self.app.remove(&items, true);
            self.app.notice = None;
        } else {
            self.ask(Dialog::Delete(items), "");
        }
    }
}

fn toggle_pin<T: Clone + Eq>(pins: &mut Vec<T>, item: &T) {
    if let Some(index) = pins.iter().position(|pin| pin == item) {
        pins.remove(index);
    } else {
        pins.push(item.clone());
    }
}
