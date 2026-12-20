//! Navigation is over commands, never over headings, gaps or disabled rows.
use super::*;
use std::time::Instant;

/// Jobs finish and available commands can change while a menu is open.
/// Never activate a different command that took over the highlighted row.
#[derive(Clone)]
pub(super) struct Selection {
    index: usize,
    name: SharedString,
}

impl Selection {
    pub(super) fn matches(&self, index: usize, name: &SharedString) -> bool {
        self.index == index && self.name == *name
    }
}

#[derive(Default)]
pub(in crate::ui) struct Navigation {
    pub(super) active: Option<Selection>,
    pub scroll: ScrollHandle,
    prefix: String,
    typed: Option<Instant>,
}

impl Navigation {
    pub(in crate::ui) fn clear_selection(&mut self) {
        self.active = None;
        self.prefix.clear();
    }

    /// Command indexes skip headings and several commands may share a row.
    pub(in crate::ui) fn select(&mut self, index: usize, name: SharedString, row: usize) {
        self.active = Some(Selection { index, name });
        self.scroll.scroll_to_item(row);
    }

    pub(in crate::ui) fn selected_name(&self, name: &str) -> bool {
        self.active
            .as_ref()
            .is_some_and(|s| s.name.as_ref() == name)
    }

    pub(in crate::ui) fn choose<'a>(
        &mut self,
        names: impl ExactSizeIterator<Item = &'a str> + Clone,
        key: &str,
        shift: bool,
    ) -> Option<usize> {
        let n = names.len();
        if n == 0 {
            return None;
        }
        let current = self.active.as_ref().map(|s| s.index).filter(|&i| i < n);
        let down = || current.map_or(0, |i| (i + 1) % n);
        let up = || current.map_or(n - 1, |i| (i + n - 1) % n);
        let index = match key {
            "home" => 0,
            "end" => n - 1,
            "tab" if shift => up(),
            "up" | "left" => up(),
            "down" | "right" | "tab" => down(),
            _ if key.chars().count() == 1 => {
                if self
                    .typed
                    .is_none_or(|t| t.elapsed() > Duration::from_millis(650))
                {
                    self.prefix.clear();
                }
                self.typed = Some(Instant::now());
                let ch = key.to_lowercase();
                let start = if self.prefix.is_empty() || self.prefix == ch {
                    self.prefix = ch;
                    down()
                } else {
                    self.prefix.push_str(&ch);
                    current.unwrap_or(0)
                };
                return names
                    .enumerate()
                    .cycle()
                    .skip(start)
                    .take(n)
                    .find_map(|(i, name)| {
                        name.to_lowercase().starts_with(&self.prefix).then_some(i)
                    });
            }
            _ => return None,
        };
        self.prefix.clear();
        Some(index)
    }
}

impl Desktop {
    pub(in crate::ui) fn menu_key(
        &mut self,
        menu: Menu,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = e.keystroke.key.as_str();
        let modifiers = e.keystroke.modifiers;
        self.apps.hover = None;
        if key == "escape" || key == "left" && self.apps.chooser.is_some() {
            if self.apps.chooser.take().is_none() {
                self.menu = None;
            }
            return;
        }
        if modifiers.secondary(cx) || modifiers.alt {
            return;
        }
        let list = match &self.apps.chooser {
            Some(chooser) => self.application_items(chooser, cx),
            None => self.menu_items(menu, cx),
        };
        let items = list.commands;
        let open = key == "right" && list.submenu.is_some_and(|i| items[i].selected);
        let navigation = match &mut self.apps.chooser {
            Some(chooser) => {
                chooser.close_at = None;
                &mut chooser.navigation
            }
            None => &mut self.navigation,
        };
        if matches!(key, "enter" | "space") || open {
            if !e.is_held
                && let Some(command) = items.iter().find(|c| c.selected)
            {
                (command.run)(self, w, cx)
            }
        } else {
            let names = items.iter().map(|item| item.name.as_ref());
            if let Some(i) = navigation.choose(names, key, modifiers.shift) {
                navigation.select(i, items[i].name.clone(), items[i].row);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Navigation;
    #[test]
    fn changed_menu_cannot_activate_a_different_command() {
        let mut nav = Navigation::default();
        nav.select(1, "Keep both".into(), 3);
        let chosen = nav.active.unwrap();
        assert!(chosen.matches(1, &"Keep both".into()));
        assert!(!chosen.matches(1, &"Replace".into()));
        assert!(!chosen.matches(2, &"Keep both".into()));
    }

    #[test]
    fn wraps_skips_and_searches() {
        let mut nav = Navigation::default();
        let names = ["Copy", "Copy path", "Paste", "Permissions"];
        assert_eq!(nav.choose(std::iter::empty(), "up", false), None);
        assert_eq!(nav.choose(names.into_iter(), "tab", true), Some(3));
        nav.select(3, names[3].into(), 3);
        assert_eq!(nav.choose(names.into_iter(), "down", false), Some(0));
        nav.select(0, names[0].into(), 0);
        assert_eq!(nav.choose(names.into_iter(), "c", false), Some(1));
        assert_eq!(nav.choose(names.into_iter(), "p", false), None);
        nav.choose(names.into_iter(), "home", false);
        let i = nav.choose(names.into_iter(), "p", false).unwrap();
        nav.select(i, names[i].into(), i);
        assert_eq!(nav.choose(names.into_iter(), "e", false), Some(3));
    }
}
