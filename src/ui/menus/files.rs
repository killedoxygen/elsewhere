//! The menus about what is in a folder: the folder in front itself, and a file or
//! several chosen in it.
use super::*;

impl Desktop {
    /// The rail shares folder commands with the background context menu.
    /// Path actions already have a home in the location's disclosure.
    pub(super) fn more_menu(&self, m: &mut MenuList, side: PaneId) {
        let id = self.app.folders.front(side).id;
        if matches!(self.app.stage(id), Stage::Open | Stage::Lost) {
            self.folder_commands(m, side);
            m.gap();
        }
        m.pane_layout(side);
        let jobs = self.transfer_badge();
        let mut transfers = m.item(Icon::Transfers, "Transfers", "");
        if jobs > 0 {
            transfers = transfers
                .glyph(Icon::Transfers, self.palette.accent)
                .trail(word(jobs.to_string()).text_color(self.palette.accent));
        }
        m.add(transfers.trail(caps("Ctrl J", self.palette)), |d| {
            d.view.transfers = true;
        });
        if !self.view.shelf {
            m.ask(
                Icon::Sliders,
                "Settings…",
                "Ctrl ,",
                Dialog::Settings,
                String::new(),
            );
        }
    }

    pub(super) fn folder_menu(&self, m: &mut MenuList, side: PaneId) {
        self.folder_commands(m, side);
        if self.comparing() {
            return;
        }
        let pane = self.app.pane(side);
        m.gap();
        m.run(Icon::GoTo, "Go to folder…", "Ctrl L", move |d| {
            d.open_path(side)
        });
        m.copy("Copy this folder’s path", "", pane.path.label());
        if let Location::Local(path) = &pane.path {
            m.action(
                Icon::Open,
                "Show in the file manager",
                "",
                Action::ShowInSystem(path.clone()),
            );
            let kept = self.app.preferences.kept.contains(path);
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

    fn folder_commands(&self, m: &mut MenuList, side: PaneId) {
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
                d.name_new(side, Named::Folder)
            });
            m.run(Icon::Plus, "New file…", "Ctrl N", move |d| {
                d.name_new(side, Named::File)
            });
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
            m.action(Icon::Clipboard, paste, "Ctrl V", Action::Paste(side));
            m.gap();
        }
        m.action(Icon::Refresh, "Refresh", "Ctrl R", Action::Refresh(side));
        m.run(Icon::Search, "Filter…", "Ctrl F", move |d| d.filter(side));
        m.ask(
            Icon::Search,
            "Look below…",
            "Ctrl ⇧ F",
            Dialog::Find(side),
            String::new(),
        );
        if app.listing(side) && app.folders.other(side).is_some_and(|p| app.listing(p)) {
            let at = point(
                px(self.layout.left_of(side) + 32.),
                px(self.layout.top(side) + metric::TOOLBAR),
            );
            m.run(Icon::Swap, "Both folders…", "", move |d| {
                d.app.folders.focus(side);
                d.open_menu(Menu::Pair, at)
            });
        }
    }

    pub(super) fn view_menu(&self, m: &mut MenuList, side: PaneId) {
        let app = &self.app;
        let pane = app.pane(side);
        m.heading("View");
        for (index, mode) in Mode::ALL.into_iter().enumerate() {
            let keys = format!("Ctrl {}", index + 1);
            m.toggle(mode.label(), &keys, pane.mode() == mode, move |d| {
                d.menu = None;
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
        if !matches!(pane.mode(), Mode::List | Mode::Tree) {
            return;
        }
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
        // Open is the same safe default as Return and double-click.
        if !several {
            m.action(Icon::Open, "Open", "↵", Action::Open(side, row));
        }
        if app.folders.pane_count() > 2 {
            m.send(Icon::Transfers, "Send to…", Action::Send(side));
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
            m.send(icon, what, Action::Send(side));
        }
        if !several {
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
                if across != side {
                    m.action(Icon::GoTo, "Open in other pane", "", over);
                }
            } else if entry.kind == Kind::File {
                if here {
                    m.action(Icon::Eye, "Preview", "Space", Action::Preview(side, row));
                }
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
        } else {
            m.run(Icon::Rename, "Rename…", "F2", move |d| {
                d.rename(side, row)
            });
        }
        if !several {
            m.action(Icon::Copy, "Duplicate", "Ctrl D", Action::Duplicate(side));
        }
        m.action(Icon::Clipboard, "Copy", "Ctrl C", Action::Copy(side, false));
        m.action(Icon::Clipboard, "Cut", "Ctrl X", Action::Cut(side));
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
            m.add(remove, move |d| d.remove(items.clone()));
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

    /// Turn a side's tab into its filter field.
    pub(in crate::ui) fn filter(&mut self, side: PaneId) {
        if let Some(other) = self.view.filter.filter(|&other| other != side) {
            self.clear_filter(other);
        }
        self.app.folders.focus(side);
        self.view.open_filter(side);
    }

    /// Remove the selection: to the trash when it can go there, otherwise after asking.
    pub(in crate::ui) fn remove(&mut self, items: std::sync::Arc<crate::model::Selection>) {
        let here = items.root.host().is_none();
        if here && self.app.preferences.trash {
            self.app.remove(&items, true);
            self.app.notice = None;
            self.binned = Some(std::time::Instant::now());
        } else {
            self.ask(Dialog::Delete(items), "");
        }
    }
}
