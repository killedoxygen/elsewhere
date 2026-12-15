//! Settings occupies the workspace beside the shelf. It owns its own focus and
//! scroll position so opening a site manager or a menu never resets the page.
mod appearance;
mod changelog;
mod column;
mod edit;
mod history;
mod items;
mod row;
mod updates;
mod view;

use super::*;
use edit::{Draft, Value};
use items::{Control, Item};
use menus::Navigation;

pub(super) const WITH_SHELF: f32 = metric::SIDEBAR + 460.;
const ROW_INSET: f32 = 8.;
const THEMES: [(&str, Option<bool>); 3] = [
    ("System", None),
    ("Light", Some(false)),
    ("Dark", Some(true)),
];

#[derive(Default)]
struct List {
    query: String,
    nav: Navigation,
}

#[derive(Default)]
pub(super) struct Page {
    pub shortcuts: Option<shortcuts::Browser>,
    pub shelf: bool,
    list: List,
    // Keep the settings search, keyboard selection and scroll offset intact.
    parent: Option<List>,
    searching: bool,
    draft: Option<Draft>,
    confirm: Option<history::Clear>,
    focus: Focus,
}

impl Page {
    fn title(&self) -> &'static str {
        if self.parent.is_some() {
            "Changelog"
        } else {
            "Settings"
        }
    }

    fn hint(&self) -> &'static str {
        if self.parent.is_some() {
            "Search changes"
        } else {
            "Search settings"
        }
    }

    fn back(&mut self) -> bool {
        let Some(list) = self.parent.take() else {
            return false;
        };
        self.list = list;
        self.searching = false;
        true
    }

    pub fn filter(&mut self, text: String) {
        self.list.query = text;
        self.confirm = None;
        self.list.nav = Navigation::default();
    }

    fn search(&mut self) {
        self.draft = None;
        self.confirm = None;
        self.searching = true;
        self.focus = Focus::TakeAndSelect;
    }

    fn field(&self) -> Option<Field> {
        if self.shortcuts.is_some() {
            return None;
        }
        if self.searching {
            Some(Field::SettingsSearch)
        } else {
            self.draft.as_ref().map(|_| Field::Preference)
        }
    }

    pub fn input(&mut self) -> Option<state::ActiveInput<'_>> {
        let field = self.field()?;
        let (text, hint) = match &self.draft {
            Some(edit) => (&edit.text, edit.value.description().hint),
            None => (&self.list.query, self.hint()),
        };
        Some((field, text, &mut self.focus, hint))
    }

    pub fn change(&mut self, text: String) {
        if let Some(edit) = &mut self.draft {
            edit.text = text;
            edit.error = None;
        }
    }

    fn selected(&self, name: &str) -> bool {
        self.field().is_none() && self.confirm.is_none() && self.list.nav.selected_name(name)
    }
}

/// A theme row has three focus stops. A progress message has none.
#[derive(Clone, Copy)]
enum Command {
    Theme(Option<bool>),
    Run(fn(&mut Desktop)),
    Edit(Value),
}

impl Item {
    fn commands(&self) -> Vec<(&'static str, Command)> {
        match self.control {
            Control::Themes => THEMES
                .map(|(name, mode)| (name, Command::Theme(mode)))
                .into(),
            Control::Check(_, run) | Control::Button(_, run) => {
                vec![(self.command_name(), Command::Run(run))]
            }
            Control::Edit(value) => vec![(self.name, Command::Edit(value))],
            Control::Status => Vec::new(),
        }
    }

    fn command_name(&self) -> &'static str {
        match self.control {
            Control::Button(name, _) if self.section == items::Section::Updates => name,
            _ => self.name,
        }
    }
}

impl Desktop {
    fn showing_changelog(&self) -> bool {
        self.settings
            .as_ref()
            .is_some_and(|page| page.parent.is_some())
    }

    pub(super) fn open_settings(&mut self) {
        self.view.transfers = false;
        // Inherit what was visible, including when a narrow window hid the
        // shelf. Toggling it on this page leaves the file view unchanged.
        let page = self.settings.get_or_insert_with(|| Page {
            shelf: self.view.shelf,
            ..Page::default()
        });
        page.shortcuts = None;
        if page.back() {
            self.show_setting(updates::NOTES);
        }
    }

    pub(super) fn settings_back_label(&self) -> &'static str {
        if let Some(keys) = self.shortcuts() {
            if !keys.browsing() {
                return "Back to shortcuts";
            }
            if keys.from_files {
                return "Back to files";
            }
            return if self.showing_changelog() {
                "Back to changelog"
            } else {
                "Back to settings"
            };
        }
        if self.showing_changelog() {
            "Back to settings"
        } else {
            "Back to files"
        }
    }

    pub(super) fn settings_back(&mut self) {
        if let Some(page) = &mut self.settings
            && let Some(keys) = &mut page.shortcuts
        {
            if !keys.browsing() {
                keys.browse();
            } else if keys.from_files {
                self.leave_settings();
            } else {
                page.shortcuts = None;
            }
            return;
        }
        if self.showing_changelog() {
            self.open_settings();
        } else {
            self.leave_settings();
        }
    }

    /// Follow the expanded row after its height changes, even when it
    /// started on the last visible line.
    fn show_setting(&self, name: &str) {
        if let Some(page) = &self.settings
            && let Some(row) = self
                .settings_items(&page.list.query)
                .iter()
                .position(|item| item.name == name)
        {
            page.list.nav.scroll.scroll_to_item(row);
        }
    }

    pub(super) fn leave_settings(&mut self) {
        self.settings = None;
    }

    pub(super) fn settings_entry(&self, line: kit::Line) -> kit::Line {
        if self.app.updates.ready() {
            line.trail(detail("Update ready", self.palette.ink_2))
        } else {
            line
        }
    }

    fn click_setting(&mut self, command: Command) {
        // Return must never trigger the previous keyboard selection.
        if let Some(page) = &mut self.settings {
            page.list.nav.clear_selection();
            self.activate_setting(command);
        }
    }

    fn activate_setting(&mut self, command: Command) {
        let Some(page) = &mut self.settings else {
            return;
        };
        page.searching = false;
        page.draft = None;
        page.confirm = None;
        match command {
            Command::Run(run) => run(self),
            Command::Theme(mode) => {
                self.app.preferences.dark = mode;
                self.app.preferences.save();
            }
            Command::Edit(value) => {
                page.draft = Some(Draft::new(value, &self.app));
                page.focus = Focus::TakeAndSelect;
                self.show_setting(value.description().name);
            }
        }
    }

    /// Keep editing keys local to the native text input. No workspace shortcuts
    /// should operate on an invisible folder selection.
    pub(super) fn settings_key(&mut self, e: &KeyDownEvent, command: bool) -> bool {
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        if self.settings.as_ref().is_some_and(|p| p.confirm.is_some()) && !command {
            self.history_key(e);
            return true;
        }
        let page = self.settings.as_mut().unwrap();
        match key {
            "w" if command && !e.is_held => self.leave_settings(),
            "left" if m.alt && !e.is_held => self.settings_back(),
            "escape" if e.is_held => {}
            "escape" if page.draft.is_some() => page.draft = None,
            "escape" if page.searching || !page.list.query.is_empty() => {
                page.filter(String::new());
                page.searching = false;
            }
            "escape" => self.settings_back(),
            "f" if command => page.search(),
            "enter" if page.draft.is_some() && !e.is_held => self.save_setting(),
            _ if command || m.alt || page.draft.is_some() => return false,
            "enter" | "down" | "up" | "tab" if page.searching => {
                page.searching = false;
                let last = key == "up" || key == "tab" && m.shift;
                self.navigate_settings(if last { "end" } else { "home" }, false);
            }
            _ if page.searching => return false,
            "enter" | "space" if e.is_held => {}
            _ => self.navigate_settings(key, m.shift),
        }
        true
    }

    fn navigate_settings(&mut self, key: &str, shift: bool) {
        let page = self.settings.as_ref().unwrap();
        if page.parent.is_some() {
            return self.navigate_changes(key, shift);
        }
        let rows = self.settings_items(&page.list.query);
        let mut commands = Vec::new();
        for (row, item) in rows.iter().enumerate() {
            for (name, command) in item.commands() {
                commands.push((name, command, row));
            }
        }
        let nav = &mut self.settings.as_mut().unwrap().list.nav;
        if matches!(key, "enter" | "space") {
            if let Some((_, command, _)) = commands
                .into_iter()
                .find(|(name, _, _)| nav.selected_name(name))
            {
                self.activate_setting(command);
            }
        } else {
            let names: Vec<_> = commands.iter().map(|c| c.0).collect();
            if let Some(i) = nav.choose(&names, key, shift) {
                let (name, _, row) = commands[i];
                nav.select(i, name.into());
                nav.scroll.scroll_to_item(row);
            }
        }
    }
}
