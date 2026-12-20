//! The keyboard. Whatever is on top owns its keys: a question from a host, a menu, a
//! sheet, a field. Only when none of them is open do keys reach the folder in use.
use super::*;
use crate::model::Batch;
use explorer::{
    Kind,
    folder::{Mode, Nav},
};

pub(super) const VIEW_MODES: [(Cmd, Mode); 4] = [
    (Cmd::List, Mode::List),
    (Cmd::Icons, Mode::Icons),
    (Cmd::Tree, Mode::Tree),
    (Cmd::Columns, Mode::Columns),
];

impl Desktop {
    pub(super) fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if e.prefer_character_input || self.editing.is_some() && self.input.read(cx).composing() {
            return;
        }
        let m = e.keystroke.modifiers;
        let command = m.secondary(cx);
        let key = e.keystroke.key.as_str();
        // Escape cancels the gesture without clearing the selection. Do not
        // change the folder under a drag via a keyboard shortcut.
        if cx.has_active_drag() {
            if key == "escape" {
                cx.stop_active_drag(w);
                cx.stop_propagation();
            }
            return;
        }
        let active = self.app.folders.active;
        let front = self.app.folders.front(active).id;
        let stage = self.app.stage(front);
        let cmd = self
            .app
            .preferences
            .shortcuts
            .resolve(&shortcuts::chord(&e.keystroke), stage == Stage::Asking);
        // An open menu, sheet or text field owns its keys. Never fall through
        // to an operation on the selection behind it.
        if let Some(id) = self.shown_login() {
            if self
                .login_field
                .as_ref()
                .is_some_and(|(_, field)| field.read(cx).composing())
            {
                return;
            }
            match key {
                "escape" => self.app.answer_login(id, None),
                "tab" | "space"
                    if !e.is_held && self.login_field.is_none() && !command && !m.alt =>
                {
                    self.choose_login(id, key, m.shift)
                }
                // Return sends what was typed. It never accepts a host's key: that takes
                // a deliberate press of its button.
                "enter" if !e.is_held && self.login_field.is_some() => self.send_secret(id, cx),
                _ => return,
            }
        } else if self.shortcuts().is_some() && self.view.dialog.is_none() && self.menu.is_none() {
            // Even quit, close, and destructive shortcuts are just answers here.
            self.shortcut_key(e, cx);
        } else if command && key == "q" {
            self.close(w, cx);
        } else if let Some((menu, _)) = self.menu {
            self.menu_key(menu, e, w, cx);
        } else if self.placement.is_some() {
            if !self.placement_key(e, command, w, cx) {
                return;
            }
        } else if let Some(dialog) = self.view.dialog.clone() {
            if !self.sheet_key(dialog, key, m, e.is_held, w, cx) {
                return;
            }
        } else if cmd == Some(Cmd::Settings) && !e.is_held {
            self.open_settings();
        } else if key == "?" || (m.shift && key == "/") {
            if self.editing.is_some() {
                return;
            }
            self.open_shortcuts();
        } else if cmd == Some(Cmd::Review) && !e.is_held {
            self.review_next();
        } else if self.view.transfers && !self.view.shelf {
            match cmd {
                Some(Cmd::Transfers) => self.view.transfers = false,
                Some(Cmd::Pause) => self.pause_or_carry_on(),
                _ if key == "escape" => self.view.transfers = false,
                _ => return,
            }
        } else if cmd == Some(Cmd::Transfers) {
            self.view.transfers = !self.view.transfers;
        } else if cmd == Some(Cmd::Pause) {
            self.pause_or_carry_on();
        } else if cmd == Some(Cmd::Shelf) {
            self.toggle_shelf();
        } else if self.settings.is_some() {
            if !self.settings_key(e, command) {
                return;
            }
        } else if let Some(cmd @ (Cmd::SplitRight | Cmd::SplitDown | Cmd::Zoom)) = cmd
            && !e.is_held
            && (cmd != Cmd::Zoom || self.app.folders.multiple())
        {
            self.pane_command(active, cmd);
        } else if cmd == Some(Cmd::Menus) && stage != Stage::Open {
            self.open_menu(Menu::Panes(active), self.pane_anchor(active));
        } else if matches!(cmd, Some(Cmd::Place | Cmd::NewTab)) && !e.is_held {
            if cmd == Some(Cmd::NewTab) {
                self.apply(Action::NewTab(active));
            } else {
                self.placement_shortcut(active);
            }
        } else if cmd == Some(Cmd::OtherTab) {
            if let Some(peer) = self.app.folders.other(active) {
                self.apply(Action::NewTab(peer));
            } else {
                self.split_pane(active, Axis::Columns);
            }
        } else if cmd == Some(Cmd::Close) && !e.is_held {
            self.apply(Action::CloseTab(front));
        } else if m.alt && !command && key.len() == 1 && matches!(key.as_bytes()[0], b'1'..=b'9') {
            let n = usize::from(key.as_bytes()[0] - b'1');
            let nth = self.app.folders.stack(active).nth(n).map(|tab| tab.id);
            if let Some(id) = nth {
                self.apply(Action::Bring(id));
            }
        } else if let Some(Field::Name(_)) = self.editing {
            match key {
                "enter" if !e.is_held => self.finish_naming(true),
                "escape" => self.finish_naming(false),
                _ => return,
            }
        } else if let Some(Field::Rail(side, RailField::Path)) = self.editing {
            match key {
                "tab" => self.complete(side),
                "up" | "down" => {
                    if let Some(s) = &mut self.suggestions {
                        s.step(if key == "down" { 1 } else { -1 })
                    }
                }
                "enter" if !e.is_held => self.go_to_typed(side),
                "escape" => self.view.rail = None,
                _ => return,
            }
        } else if stage == Stage::Opening {
            match key {
                "escape" => self.apply(Action::CancelConnect(front)),
                "tab" => self.cycle_pane(m.shift),
                _ => return,
            }
        } else if stage == Stage::Asking {
            let typed = self
                .app
                .folders
                .tab(front)
                .is_some_and(|tab| !tab.ask.address.is_empty());
            match key {
                "tab" if !e.is_held && m.shift => {
                    self.open_menu(Menu::Protocols, self.protocol_anchor())
                }
                "tab" if !e.is_held => self.cycle_pane(m.shift),
                _ if cmd == Some(Cmd::Aliases) && !e.is_held => self.toggle_aliases(front, false),
                _ if cmd == Some(Cmd::Addresses) && !e.is_held => self.toggle_aliases(front, true),
                "escape" if typed => self.reset_address(front, ""),
                // A question that was only just asked can be taken back.
                "escape" if self.app.folders.count(active) > 1 => {
                    self.apply(Action::CloseTab(front))
                }
                "up" | "down" => self.choose(front, key == "down"),
                "enter" if !e.is_held => self.go(front, command),
                "f5" => self.apply(Action::ReloadHosts),
                _ if cmd == Some(Cmd::Refresh) => self.apply(Action::ReloadHosts),
                _ => return,
            }
        } else if let Some(Field::Rail(side, RailField::Filter)) = self.editing
            && self.input.read(cx).focus.is_focused(w)
        {
            match key {
                "escape" => self.clear_filter(side),
                "enter" | "down" => self.focus.focus(w, cx),
                _ if key == "tab" || cmd == Some(Cmd::Find) => self.search_filter(side),
                _ => return,
            }
        } else if key == "tab" {
            self.cycle_pane(m.shift);
        } else if self.comparing() && cmd == Some(Cmd::Compare) {
            self.apply(Action::CloseCompare);
        } else if self.comparing() {
            self.compare_key(key, command);
        } else if self.searching(front) {
            if cmd == Some(Cmd::Find) || key == "f" && command {
                self.open_search(active);
            } else if cmd == Some(Cmd::Refresh) || key == "f5" {
                self.apply(Action::Refresh(active));
            } else if let Some(cmd @ (Cmd::GoTo | Cmd::Back | Cmd::Forward | Cmd::NewFolder)) = cmd
            {
                self.pane_command(active, cmd);
            } else if !self.match_key(active, key) {
                return;
            }
        } else if stage == Stage::Open {
            if !self.file_key(e, cmd, w, cx) {
                return;
            }
        } else {
            return;
        }
        cx.stop_propagation();
        w.prevent_default();
        cx.notify();
    }

    fn pause_or_carry_on(&mut self) {
        let paused = !self.app.jobs.group(crate::model::Group::Paused).is_empty();
        self.apply(Action::Batch(if self.app.busy() || !paused {
            Batch::Pause
        } else {
            Batch::Resume
        }));
    }

    /// Go where the path field says: a path here, `~`, or something under this folder.
    fn go_to_typed(&mut self, side: PaneId) {
        let typed = self.view.rail_input.text.trim().to_owned();
        self.view.rail = None;
        if typed.is_empty() {
            return;
        }
        if let Some(address) = self.app.typed_address(side, &typed) {
            return match address {
                Ok(request) => self.app.open_in(side, request),
                Err(e) => self.app.notice(e.to_string()),
            };
        }
        let selected = self
            .suggestions
            .as_ref()
            .filter(|s| s.prefix != typed)
            .and_then(|s| s.selected());
        let to = self
            .app
            .typed_path(side, selected.as_deref().unwrap_or(&typed));
        self.apply(Action::Navigate(side, to));
    }

    /// Commands shared with menus always target the pane they were invoked in.
    pub(super) fn pane_command(&mut self, side: PaneId, cmd: Cmd) -> bool {
        match cmd {
            Cmd::SplitRight => self.split_pane(side, Axis::Columns),
            Cmd::SplitDown => self.split_pane(side, Axis::Rows),
            Cmd::Zoom => {
                self.app.close_comparison();
                self.app.folders.focus(side);
                self.view.zoom = !self.view.zoom;
            }
            Cmd::GoTo => self.open_path(side),
            Cmd::Find => self.open_search(side),
            Cmd::Filter => self.filter(side),
            Cmd::NewFolder => self.name_new(side, Named::Folder),
            Cmd::NewFile => self.name_new(side, Named::File),
            Cmd::Copy => self.apply(Action::Copy(side, false)),
            Cmd::Cut => self.apply(Action::Cut(side)),
            Cmd::Paste => self.apply(Action::Paste(side)),
            Cmd::Duplicate => self.apply(Action::Duplicate(side)),
            Cmd::Undo | Cmd::Redo => self.app.undo(cmd == Cmd::Redo),
            Cmd::Refresh => self.apply(Action::Refresh(side)),
            Cmd::Back => self.apply(Action::History(side, Nav::Back)),
            Cmd::Forward => self.apply(Action::History(side, Nav::Forward)),
            _ => {
                let Some((_, mode)) = VIEW_MODES.into_iter().find(|&(key, _)| key == cmd) else {
                    return false;
                };
                self.apply(Action::Layout(side, mode));
            }
        }
        true
    }

    /// Keys for the folder in use. True when the key was one of them.
    fn file_key(
        &mut self,
        e: &KeyDownEvent,
        cmd: Option<Cmd>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        let s = self.app.folders.active;
        let tab = self.app.folders.front(s);
        let id = tab.id;
        let pane = &tab.folder;
        let focus = pane.focus;
        let chosen = pane.selected.len();
        let one = (chosen == 1).then(|| pane.selected.iter().next()).flatten();
        match cmd {
            Some(Cmd::Menus) => self.open_menu(Menu::Workspace(s), self.layout.toolbar_anchor(s)),
            Some(Cmd::Undo | Cmd::Redo) if e.is_held => (),
            None if !cfg!(target_os = "macos") && key == "y" && m.control && !m.alt && !m.shift => {
                if !e.is_held {
                    self.app.undo(true);
                }
            }
            _ if key == "menu" || matches!(cmd, Some(Cmd::SelectionMenu | Cmd::FolderMenu)) => {
                if e.is_held {
                    return true;
                }
                let r = self.layout.rect(s);
                let (menu, offset) = match focus {
                    Some(row) if cmd != Some(Cmd::FolderMenu) && row < pane.rows() => {
                        (Menu::File(s, row), 32.)
                    }
                    _ => (Menu::Folder(s), r.width - 24.),
                };
                self.open_menu(
                    menu,
                    point(px(r.x + offset), px(r.y + workspace::RAIL + 4.)),
                );
            }
            _ if key == "insert" && cfg!(windows) && m.shift => self.apply(Action::Paste(s)),
            Some(Cmd::CopyPath) => {
                if let Some(row) = one {
                    cx.write_to_clipboard(ClipboardItem::new_string(pane.location(row).label()));
                }
            }
            _ if key == "insert" && cfg!(windows) && m.control => {
                self.apply(Action::Copy(s, false))
            }
            Some(Cmd::SavePair) => {
                if let Some(pair) = self.app.pair() {
                    self.ask(Dialog::Pin, pair.name)
                }
            }
            Some(Cmd::Info) => {
                if let Some(items) = self.chosen(s) {
                    self.open_info(items);
                }
            }
            Some(Cmd::Both) if chosen == 1 => self.view_both(),
            Some(Cmd::Preview) if focus.is_some() && self.typing_in(id).is_none() => {
                self.apply(Action::Preview(s, focus.unwrap()))
            }
            Some(Cmd::Edit) => {
                if let Some(row) = one.filter(|&row| pane.at(row).kind == Kind::File)
                    && let Some(node) = tab.row_node(row)
                {
                    self.apply(Action::EditFile(node));
                }
            }
            Some(Cmd::Compare) => self.apply(Action::Compare),
            Some(Cmd::Twin) if chosen == 1 => self.find_twin(s),
            Some(Cmd::Hidden) => self.apply(Action::ToggleHidden(s)),
            _ if key == "f5" && !m.modified() => self.apply(Action::Refresh(s)),
            Some(Cmd::Refresh) => {
                self.apply(Action::ReloadHosts);
                self.apply(Action::Refresh(s))
            }
            Some(Cmd::SelectAll) => self.apply(Action::SelectAll(s)),
            _ if key == "[" && m.platform => self.apply(Action::History(s, Nav::Back)),
            _ if key == "]" && m.platform => self.apply(Action::History(s, Nav::Forward)),
            _ if cmd == Some(Cmd::Parent) || key == "up" && m.secondary(cx) => {
                self.apply(Action::History(s, Nav::Go))
            }
            _ if key == "down" && m.secondary(cx) && !e.is_held && focus.is_some() => {
                self.apply(Action::Open(s, focus.unwrap()))
            }
            Some(Cmd::Beside) => {
                let r = self.layout.rect(s);
                let at = point(px(r.x + 60.), px(r.y + workspace::RAIL - 6.));
                self.open_beside(s, at);
            }
            _ if key == "backspace" && self.typing_in(id).is_none() => {
                self.apply(Action::History(s, Nav::Go))
            }
            _ if key == "escape" && self.view.rail == Some((s, RailField::Filter)) => {
                self.clear_filter(s)
            }
            _ if key == "escape" && !self.app.cut_files().is_empty() => self.app.cancel_cut(),
            _ if key == "escape" => self.apply(Action::Deselect(s)),
            Some(Cmd::Send) => self.apply(Action::Send(s)),
            Some(Cmd::Rename) if chosen > 1 => {
                if let Some(items) = self.chosen(s) {
                    self.ask(Dialog::Rename(items), "");
                }
            }
            Some(Cmd::Rename) => {
                if let Some(row) = one {
                    self.rename(s, row);
                }
            }
            Some(Cmd::Delete) if chosen > 0 && !e.is_held => {
                if let Some(items) = self.chosen(s) {
                    self.remove(items);
                }
            }
            // Pane management already handled key repeat above.
            Some(Cmd::SplitRight | Cmd::SplitDown | Cmd::Zoom) => {
                return explorer::view::key(self, id, e, w, cx);
            }
            Some(Cmd::Duplicate) if chosen == 0 => return explorer::view::key(self, id, e, w, cx),
            _ => {
                return cmd.is_some_and(|cmd| self.pane_command(s, cmd))
                    || explorer::view::key(self, id, e, w, cx);
            }
        }
        true
    }

    /// What is being typed to jump to a name in a folder, while it is fresh.
    fn typing_in(&self, id: TabId) -> Option<String> {
        self.states.get(&id)?.typing()
    }

    /// Select, in the other pane, the item with the same name as the one selected here.
    fn find_twin(&mut self, source: PaneId) {
        let Some(name) = self
            .app
            .pane(source)
            .selection()
            .next()
            .map(|entry| entry.name.clone())
        else {
            return;
        };
        let Some(other) = self.app.folders.other(source) else {
            return;
        };
        let pane = self.app.pane_mut(other);
        match pane.find(&name) {
            Some(row) => {
                pane.select(row, false, false);
                pane.scroll_to = Some(row);
                self.app.folders.focus(other);
            }
            None => {
                let message = if pane.search.is_empty() {
                    "Nothing in the other pane has that name."
                } else {
                    "Nothing in the filtered list in the other pane has that name."
                };
                self.app.notice(message)
            }
        }
    }

    /// Show the selected file beside the one with its name in the other pane.
    pub(super) fn view_both(&mut self) {
        let source = self.app.folders.active;
        if let Some(files) = self.app.preview_versions(source) {
            self.view.ask(
                Dialog::Versions(files, self.app.folders.side(source)),
                String::new(),
            );
        }
    }
}
