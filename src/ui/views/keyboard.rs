use super::*;

impl Desktop {
    pub(in crate::ui) fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if e.prefer_character_input || self.editing.is_some() && self.input.read(cx).composing() {
            return;
        }
        let m = e.keystroke.modifiers;
        let command = m.secondary(cx);
        let key = e.keystroke.key.as_str();
        // An open menu, dialog or text field owns its keys. Never fall through
        // to an operation on the selection behind it.
        if let Some(challenge) = self.app.login() {
            let id = challenge.id;
            if self
                .login_field
                .as_ref()
                .is_some_and(|(_, field)| field.read(cx).composing())
            {
                return;
            }
            match key {
                "escape" => self.app.answer_login(id, None),
                "enter" if !e.is_held && challenge.question.needs_text() => {
                    self.send_secret(id, cx)
                }
                _ => return,
            }
        } else if let Some((Menu::Protocols(index), pos)) = self.menu {
            use connect::form::{ServerForm, Service};
            let count = Service::ALL.len();
            match key {
                "escape" | "tab" => self.menu = None,
                "up" => self.menu = Some((Menu::Protocols((index + count - 1) % count), pos)),
                "down" => self.menu = Some((Menu::Protocols((index + 1) % count), pos)),
                "enter" if !e.is_held => ServerForm::open(Service::ALL[index], self, w, cx),
                _ => return,
            }
        } else if self.menu.is_some() {
            if key == "escape" {
                self.menu = None;
            }
        } else if command && matches!(key, "w" | "q") {
            if self.app.busy() || !self.app.edits.is_empty() {
                self.ask(Dialog::Quit, "")
            } else {
                w.remove_window()
            }
        } else if let Some(dialog) = self.app.view.dialog.clone() {
            match (key, dialog) {
                ("tab" | "escape" | "enter", Dialog::Server(form)) if !e.is_held => {
                    form.key(key, m.shift, w, cx, self)
                }
                ("escape", Dialog::Connect) if !self.app.view.address.is_empty() => {
                    self.reset_address("")
                }
                ("tab", Dialog::Connect) if !e.is_held => {
                    self.open_menu(Menu::Protocols(0), self.protocol_anchor())
                }
                ("escape", _) | ("space", Dialog::Preview(..) | Dialog::Versions(..)) => {
                    self.dismiss()
                }
                ("tab" | "left" | "right", Dialog::Versions(files, side)) => {
                    let next = match key {
                        "left" => Side::Local,
                        "right" => Side::Remote,
                        _ => side.opposite(),
                    };
                    self.app.view.dialog = Some(Dialog::Versions(files, next));
                }
                (_, Dialog::Versions(..)) => return,
                ("up" | "down", Dialog::Connect) => self.choose(key == "down"),
                ("enter", Dialog::Connect) if !e.is_held => self.go(None, command),
                ("up" | "down" | "left" | "right", Dialog::Preview(side, index, _)) => {
                    if let Some(next) =
                        index.checked_add_signed(if matches!(key, "up" | "left") { -1 } else { 1 })
                    {
                        self.app.apply(Action::Preview(side, next))
                    }
                }
                ("enter", Dialog::Delete(..) | Dialog::ForgetSite(_) | Dialog::Quit) => {}
                ("enter", _) if !e.is_held => self.submit(),
                _ => return,
            }
        } else if command && key == "," {
            self.ask(Dialog::Settings, "");
        } else if command && key == "k" {
            self.app.apply(Action::ChooseHost)
        } else if self.app.view.transfers && !self.app.view.sidebar_visible {
            if key == "escape" || (command && key == "j") {
                self.app.view.transfers = false;
            }
        } else if self.app.connecting() && key == "escape" {
            self.app.apply(Action::CancelConnect)
        } else if command && key == "j" {
            self.app.view.transfers = !self.app.view.transfers;
        } else if !self.connected() && !self.app.view.connect.local {
            if self.app.connecting() {
                return;
            }
            match key {
                "tab" if !e.is_held => self.open_menu(Menu::Protocols(0), self.protocol_anchor()),
                "l" if command => self.ask(Dialog::GoTo(Side::Local), self.app.local.path.label()),
                "escape" => self.reset_address(""),
                "up" | "down" => self.choose(key == "down"),
                "enter" if !e.is_held => self.go(None, command),
                "f5" => self.app.apply(Action::ReloadHosts),
                "r" if command => self.app.apply(Action::ReloadHosts),
                _ => return,
            }
        } else if let Some(Field::Filter(s)) = self.editing
            && self.input.read(cx).focus.is_focused(w)
        {
            match key {
                "escape" => self.clear_filter(s),
                "enter" => self.focus.focus(w, cx),
                _ => return,
            }
        } else if command && key == "b" && self.layout.width >= metric::SIDEBAR_FROM {
            self.app.view.sidebar = Some(!self.app.view.sidebar_visible);
        } else if !self.connected() && (key == "tab" || (key == "enter" && command)) {
            self.app.apply(Action::ChooseHost)
        } else if !self.connected() && command && matches!(key, "d" | "s" | "g") {
            return;
        } else if key == "tab" {
            self.app.apply(Action::Focus(self.app.active.opposite()));
        } else if self.comparing() && command && m.shift && key == "s" {
            self.app.apply(Action::CloseCompare);
        } else if self.comparing() {
            self.compare_key(key, command);
        } else {
            self.file_key(key, m, command);
        }
        cx.stop_propagation();
        w.prevent_default();
        cx.notify();
    }
    pub(super) fn clear_filter(&mut self, side: Side) {
        self.app.view.search = None;
        self.app.view.search_text.clear();
        self.app.apply(Action::Filter(side, String::new()));
    }
    pub(super) fn filter(&mut self, side: Side) {
        if let Some(other) = self.app.view.search {
            self.clear_filter(other);
        }
        self.app.active = side;
        self.app.view.open_search(side);
    }
    fn file_key(&mut self, key: &str, m: Modifiers, command: bool) {
        let s = self.app.active;
        let pane = self.app.pane(s);
        let focus = pane.focus;
        let count = pane.visible.len();
        let select = |row| Action::Select {
            side: s,
            row,
            extend: m.shift,
            toggle: false,
            reveal: true,
        };
        let action = match key {
            "v" if command => Action::Paste(s),
            "insert" if cfg!(windows) && m.shift => Action::Paste(s),
            "c" if command => Action::Copy(s, false),
            "insert" if cfg!(windows) && m.control => Action::Copy(s, false),
            "space" if m.shift && pane.selected.len() == 1 && self.connected() => {
                return self.view_both();
            }
            "space" if focus.is_some() => Action::Preview(s, focus.unwrap()),
            "e" if command => {
                let Some(entry) = pane.selection().next().filter(|e| e.kind == Kind::File) else {
                    return;
                };
                let Ok(node) = self.app.node(s).child(&entry.name) else {
                    return;
                };
                Action::EditFile(node)
            }
            "s" if command && m.shift => Action::Compare,
            "g" if command && pane.selected.len() == 1 => return self.find_counterpart(s),
            "d" if command => {
                if let Some(pair) = self.app.pair() {
                    self.ask(Dialog::Pin, pair.name)
                }
                return;
            }
            "l" if command => return self.ask(Dialog::GoTo(s), pane.path.label()),
            "f" if command && m.shift => return self.ask(Dialog::Find(s), ""),
            "f" if command => return self.filter(s),
            "h" | "." if command => Action::ToggleHidden(s),
            "f5" | "r" if key == "f5" || command => {
                self.app.apply(Action::ReloadHosts);
                Action::Refresh(s)
            }
            "n" if command && m.shift => return self.ask(Dialog::NewFolder(s), ""),
            "a" if command => Action::SelectAll(s),
            "left" if m.alt => Action::History(s, Nav::Back),
            "right" if m.alt => Action::History(s, Nav::Forward),
            "up" if m.alt || command => Action::History(s, Nav::Go),
            "backspace" => Action::History(s, Nav::Go),
            "escape" if self.app.view.search == Some(s) => return self.clear_filter(s),
            "escape" => Action::Deselect(s),
            "enter" if command => Action::Send(s),
            "enter" if focus.is_some() => Action::Open(s, focus.unwrap()),
            "home" if count > 0 => select(0),
            "end" if count > 0 => select(count - 1),
            "down" if count > 0 => select(focus.map_or(0, |i| (i + 1).min(count - 1))),
            "up" if count > 0 => select(focus.unwrap_or(count).saturating_sub(1)),
            "f2" | "delete" if pane.selected.len() == 1 => {
                let Some(entry) = pane.selection().next().cloned() else {
                    return;
                };
                if key == "f2" {
                    self.ask(Dialog::Rename(s, entry.name.clone()), entry.name)
                } else {
                    self.ask(Dialog::Delete(s, entry.name, entry.kind), "")
                }
                return;
            }
            _ => return,
        };
        self.app.apply(action);
    }
    fn compare_key(&mut self, key: &str, command: bool) {
        let side = self.app.active;
        let table = &mut self.app.view.table;
        let n = table.lines.len();
        let action = match key {
            "escape" => Action::CloseCompare,
            "enter" => Action::Review(side),
            "left" => Action::Focus(Side::Local),
            "right" => Action::Focus(Side::Remote),
            "a" if command => Action::Tick {
                rows: table.totals(side).offered.iter().collect(),
                source: side,
                on: true,
            },
            "up" | "down" | "home" | "end" if n > 0 => {
                let next = match key {
                    "home" => 0,
                    "end" => n - 1,
                    "up" => table.cursor.unwrap_or(0).saturating_sub(1),
                    _ => table.cursor.map_or(0, |i| (i + 1).min(n - 1)),
                };
                table.cursor = Some(next);
                self.comparison
                    .scroll_to_item(next, ScrollStrategy::Nearest);
                return;
            }
            "space" if let Some(i) = table.cursor => return self.toggle_comparison(side, i, true),
            _ => return,
        };
        self.app.apply(action)
    }
}
