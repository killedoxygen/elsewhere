//! Navigation is over commands, never over headings, gaps or disabled rows.
use super::*;
use std::time::Instant;

#[derive(Default)]
pub(in crate::ui) struct Navigation {
    pub active: Option<usize>,
    pub scroll: ScrollHandle,
    prefix: String,
    typed: Option<Instant>,
}

impl Navigation {
    fn choose(&mut self, names: &[&str], key: &str, shift: bool) -> Option<usize> {
        let n = names.len();
        if n == 0 {
            return None;
        }
        let current = self.active.filter(|&i| i < n);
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
                return (0..n)
                    .map(|i| (start + i) % n)
                    .find(|&i| names[i].to_lowercase().starts_with(&self.prefix));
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
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = e.keystroke.key.as_str();
        let modifiers = e.keystroke.modifiers;
        if key == "escape" {
            if self.menu.take().is_none() {
                self.dismiss()
            }
            return;
        }
        if modifiers.secondary(cx) || modifiers.alt {
            return;
        }
        let items = match self.menu {
            Some((menu, _)) => self.menu_items(menu, cx),
            None => self.settings(cx),
        }
        .commands;
        if matches!(key, "enter" | "space") {
            if !e.is_held
                && let Some(i) = self.navigation.active
                && let Some(command) = items.get(i)
            {
                (command.run)(self, w, cx)
            }
        } else {
            let names = items
                .iter()
                .map(|item| item.name.as_ref())
                .collect::<Vec<_>>();
            if let Some(i) = self.navigation.choose(&names, key, modifiers.shift) {
                self.navigation.active = Some(i);
                self.navigation.scroll.scroll_to_item(items[i].row);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Navigation;
    #[test]
    fn wraps_skips_and_searches() {
        let mut nav = Navigation::default();
        let names = ["Copy", "Copy path", "Paste", "Permissions"];
        assert_eq!(nav.choose(&[], "up", false), None);
        assert_eq!(nav.choose(&names, "tab", true), Some(3));
        nav.active = Some(3);
        assert_eq!(nav.choose(&names, "down", false), Some(0));
        nav.active = Some(0);
        assert_eq!(nav.choose(&names, "c", false), Some(1));
        assert_eq!(nav.choose(&names, "p", false), None);
        nav.choose(&names, "home", false);
        nav.active = nav.choose(&names, "p", false);
        assert_eq!(nav.choose(&names, "e", false), Some(3));
    }
}
