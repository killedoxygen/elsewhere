//! The keyboard. Whatever is on top owns its keys: a question from a host, a menu, a
//! sheet, a field. Only when none of them is open do keys reach the folder in use.
use super::*;
use crate::model::Batch;
use explorer::{
    Kind,
    folder::{Mode, Nav},
};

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
        } else if command && key == "," && !e.is_held {
            self.open_settings();
        } else if key == "?" || (m.shift && key == "/") {
            if self.editing.is_some() {
                return;
            }
            self.ask(Dialog::Keys, "");
        } else if command && m.shift && key == "j" && !e.is_held {
            self.review_next();
        } else if self.view.transfers && !self.view.shelf {
            match key {
                "escape" => self.view.transfers = false,
                "j" if command => self.view.transfers = false,
                "." if command => self.pause_or_carry_on(),
                _ => return,
            }
        } else if command && key == "j" {
            self.view.transfers = !self.view.transfers;
        } else if command && key == "." {
            self.pause_or_carry_on();
        } else if command && key == "b" {
            self.toggle_shelf();
        } else if self.settings.is_some() {
            if !self.settings_key(e, command) {
                return;
            }
        } else if command && matches!(key, "\\" | "|") && !e.is_held {
            self.split_pane(
                active,
                if m.shift || key == "|" {
                    Axis::Rows
                } else {
                    Axis::Columns
                },
            );
        } else if command && m.shift && key == "m" && !e.is_held && self.app.folders.multiple() {
            self.app.close_comparison();
            self.view.zoom = !self.view.zoom;
        } else if key == "f10" && !m.shift && stage != Stage::Open {
            self.open_menu(Menu::Panes(active), self.pane_anchor(active));
        } else if command && key == "t" && !e.is_held {
            if m.shift {
                self.close_fields();
                self.apply(Action::NewTab(active));
            } else {
                self.placement_shortcut(active);
            }
        } else if command && key == "k" {
            if let Some(peer) = self.app.folders.other(active) {
                self.apply(Action::NewTab(peer));
            } else {
                self.split_pane(active, Axis::Columns);
            }
        } else if command && key == "w" && !e.is_held {
            self.apply(Action::CloseTab(front));
        } else if m.alt && key.len() == 1 && matches!(key.as_bytes()[0], b'1'..=b'9') {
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
        } else if let Some(Field::Path(side)) = self.editing {
            match key {
                "tab" => self.complete(side),
                "up" | "down" => {
                    if let Some(s) = &mut self.suggestions {
                        s.step(if key == "down" { 1 } else { -1 })
                    }
                }
                "enter" if !e.is_held => self.go_to_typed(side),
                "escape" => self.view.path = None,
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
                "h" if command && m.shift && !e.is_held => self.toggle_aliases(front, false),
                "i" if command && !e.is_held => self.toggle_aliases(front, true),
                "escape" if typed => self.reset_address(front, ""),
                // A question that was only just asked can be taken back.
                "escape" if self.app.folders.count(active) > 1 => {
                    self.apply(Action::CloseTab(front))
                }
                "up" | "down" => self.choose(front, key == "down"),
                "enter" if !e.is_held => self.go(front, None, command),
                "f5" => self.apply(Action::ReloadHosts),
                "r" if command => self.apply(Action::ReloadHosts),
                _ => return,
            }
        } else if let Some(Field::Filter(side)) = self.editing
            && self.input.read(cx).focus.is_focused(w)
        {
            match key {
                "escape" => self.clear_filter(side),
                "enter" | "down" => self.focus.focus(w, cx),
                "tab" => {
                    // The same words, looked for in everything below.
                    let pattern = format!("*{}*", self.view.filter_text);
                    self.clear_filter(side);
                    self.look_below(side, &pattern);
                }
                _ => return,
            }
        } else if key == "tab" {
            self.cycle_pane(m.shift);
        } else if self.comparing() && command && m.shift && key == "s" {
            self.apply(Action::CloseCompare);
        } else if self.comparing() {
            self.compare_key(key, command);
        } else if self.searching(front) {
            self.match_key(active, key, command);
        } else if stage == Stage::Open {
            if !self.file_key(e, command, w, cx) {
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
        let typed = self.view.path_text.trim().to_owned();
        self.view.path = None;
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

    /// Keys for the folder in use. True when the key was one of them.
    fn file_key(
        &mut self,
        e: &KeyDownEvent,
        command: bool,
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
        let action = match key {
            "f10" if !m.shift => {
                self.open_menu(
                    Menu::Workspace(s),
                    point(
                        px(self.layout.left_of(s) + 32.),
                        px(self.layout.top(s) + workspace::RAIL),
                    ),
                );
                return true;
            }
            "menu" | "f10" if key == "menu" || m.shift => {
                if e.is_held {
                    return true;
                }
                let menu = match focus.filter(|&i| !command && i < pane.rows()) {
                    Some(row) => Menu::File(s, row),
                    None => Menu::Folder(s),
                };
                let x = self.layout.left_of(s)
                    + if matches!(menu, Menu::Folder(_)) {
                        self.layout.pane(s) - 24.
                    } else {
                        32.
                    };
                self.open_menu(
                    menu,
                    point(px(x), px(self.layout.top(s) + workspace::RAIL + 4.)),
                );
                return true;
            }
            "v" if command => Action::Paste(s),
            "insert" if cfg!(windows) && m.shift => Action::Paste(s),
            "c" if command && m.shift => {
                if let Some(row) = one {
                    cx.write_to_clipboard(ClipboardItem::new_string(pane.location(row).label()));
                }
                return true;
            }
            "c" if command => Action::Copy(s, false),
            "insert" if cfg!(windows) && m.control => Action::Copy(s, false),
            "x" if command => Action::Cut(s),
            "d" if command && m.shift => {
                if let Some(pair) = self.app.pair() {
                    self.ask(Dialog::Pin, pair.name)
                }
                return true;
            }
            "d" if command && chosen > 0 => Action::Duplicate(s),
            "i" if command => {
                if let Some(items) = self.chosen(s) {
                    self.open_info(items);
                }
                return true;
            }
            "space" if m.shift && chosen == 1 => {
                self.view_both();
                return true;
            }
            "space" if focus.is_some() && self.typing_in(id).is_none() => {
                Action::Preview(s, focus.unwrap())
            }
            "e" if command => {
                let Some(row) = one.filter(|&row| pane.at(row).kind == Kind::File) else {
                    return true;
                };
                match self.node_of(id, row) {
                    Some(node) => Action::EditFile(node),
                    None => return true,
                }
            }
            "s" if command && m.shift => Action::Compare,
            "g" if command && chosen == 1 => {
                self.find_twin(s);
                return true;
            }
            "l" if command => {
                self.open_path(s);
                return true;
            }
            "f" if command && m.shift => {
                self.ask(Dialog::Find(s), "");
                return true;
            }
            "f" if command => {
                self.filter(s);
                return true;
            }
            "h" if command => Action::ToggleHidden(s),
            "f5" => Action::Refresh(s),
            "r" if command => {
                self.apply(Action::ReloadHosts);
                Action::Refresh(s)
            }
            "n" if command && m.shift => {
                self.name_new(s, Named::Folder);
                return true;
            }
            "n" if command => {
                self.name_new(s, Named::File);
                return true;
            }
            "a" if command => Action::SelectAll(s),
            "1" | "2" | "3" | "4" if command => {
                let mode = Mode::ALL[usize::from(key.as_bytes()[0] - b'1')];
                Action::Layout(s, mode)
            }
            "[" if m.platform => Action::History(s, Nav::Back),
            "]" if m.platform => Action::History(s, Nav::Forward),
            "left" if m.alt => Action::History(s, Nav::Back),
            "right" if m.alt => Action::History(s, Nav::Forward),
            "up" if m.alt || command => Action::History(s, Nav::Go),
            "down" if command && !e.is_held && focus.is_some() => Action::Open(s, focus.unwrap()),
            "down" if m.alt => {
                let steps = words::crumbs::trail(&pane.path, &pane.home).len();
                let at = point(
                    px(self.layout.left_of(s) + 60.),
                    px(self.layout.top(s) + workspace::RAIL - 6.),
                );
                self.open_beside(s, steps.saturating_sub(1), at);
                return true;
            }
            "backspace" if self.typing_in(id).is_none() => Action::History(s, Nav::Go),
            "escape" if self.view.filter == Some(s) => {
                self.clear_filter(s);
                return true;
            }
            "escape" if !self.app.cut_files().is_empty() => {
                self.app.cancel_cut();
                return true;
            }
            "escape" => Action::Deselect(s),
            "enter" if command => Action::Send(s),
            "f2" if chosen > 1 => {
                if let Some(items) = self.chosen(s) {
                    self.ask(Dialog::Rename(items), "");
                }
                return true;
            }
            "f2" => {
                if let Some(row) = one {
                    self.rename(s, row);
                }
                return true;
            }
            "delete" if chosen > 0 => {
                if let Some(items) = self.chosen(s) {
                    self.remove(items);
                }
                return true;
            }
            // Everything else moves through the folder, in whichever layout it is in.
            _ if !command => return explorer::view::key(self, id, e, w, cx),
            _ => return false,
        };
        self.apply(action);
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
