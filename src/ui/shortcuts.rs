//! The shortcut page owns the keyboard throughout a drill or a recording.
//! Neither mode invokes a command or synthesizes a workspace event.
mod board;
mod drill;
mod view;

use drill::Drill;

use super::*;
use crate::model::shortcuts::{Bindings, Command, GROUPS};

pub(super) fn display(keys: &str) -> String {
    if cfg!(target_os = "macos") {
        keys.replace("Ctrl", "⌘")
    } else {
        keys.into()
    }
}

pub(super) fn chord(stroke: &Keystroke) -> String {
    let m = stroke.modifiers;
    let (primary, other) = if cfg!(target_os = "macos") {
        (m.platform, m.control)
    } else {
        (m.control, m.platform)
    };
    let mut keys = String::with_capacity(16);
    if other {
        keys.push_str("System ");
    }
    if primary {
        keys.push_str("Ctrl ");
    }
    if m.alt {
        keys.push_str("Alt ");
    }
    if m.shift || stroke.key == "|" {
        keys.push_str("⇧ ");
    }
    let key = match stroke.key.as_str() {
        "up" => "↑",
        "down" => "↓",
        "left" => "←",
        "right" => "→",
        "enter" => "↵",
        "space" => "Space",
        "tab" => "Tab",
        "delete" => "Del",
        "backspace" => "⌫",
        "escape" => "Esc",
        "|" => "\\",
        other => &other.to_ascii_uppercase(),
    };
    keys.push_str(key);
    keys
}

#[derive(Default)]
pub(super) struct Browser {
    pub from_files: bool,
    group: usize,
    index: usize,
    scroll: ScrollHandle,
    mode: Mode,
    held: String,
    function_row: bool,
}

#[derive(Default)]
enum Mode {
    #[default]
    Browse,
    Record(Option<String>),
    Practice(Drill),
}

impl Browser {
    fn commands(&self) -> &'static [Command] {
        GROUPS[self.group].commands
    }

    fn selected(&self) -> Command {
        self.commands()[self.index]
    }

    fn choose(&mut self, group: usize, index: usize) {
        self.mode = Mode::Browse;
        self.function_row = false;
        self.held.clear();
        self.group = group;
        self.index = index;
        self.scroll.scroll_to_item(index);
    }

    fn practice(&mut self) {
        self.held.clear();
        self.mode = Mode::Practice(Drill::new(self.commands()));
    }

    fn change_group(&mut self, group: usize) {
        if group == self.group {
            return;
        }
        self.choose(group, 0);
    }

    pub(super) fn browsing(&self) -> bool {
        matches!(self.mode, Mode::Browse)
    }

    pub(super) fn browse(&mut self) {
        self.choose(self.group, self.index);
    }

    fn tap_key(&mut self, key: &str) {
        let Mode::Record(candidate) = &mut self.mode else {
            return;
        };
        if key == "Fn" {
            let selected = candidate.as_deref().is_some_and(board::uses_functions);
            self.function_row = !(self.function_row || selected);
            if selected {
                *candidate = candidate
                    .as_deref()
                    .and_then(|s| s.rsplit_once(' '))
                    .map(|(m, _)| m.to_owned());
            }
            return;
        }
        let modifiers = ["Ctrl", "Alt", "⇧"];
        let current = candidate.as_deref().unwrap_or(&self.held);
        let mut next = modifiers
            .into_iter()
            .filter(|&m| current.split_whitespace().any(|k| k == m) != (key == m))
            .collect::<Vec<_>>();
        if !modifiers.contains(&key) {
            next.push(key);
        }
        *candidate = (!next.is_empty()).then(|| next.join(" "));
    }

    fn record(&mut self) {
        if self.selected().fixed().is_none() {
            self.mode = Mode::Record(None);
        }
    }
}

impl Desktop {
    pub(super) fn open_shortcuts(&mut self) {
        let from_files = self.settings.is_none();
        if from_files {
            self.open_settings();
        }
        if let Some(page) = &mut self.settings {
            page.shortcuts = Some(Browser {
                from_files,
                ..Browser::default()
            });
        }
    }

    pub(super) fn shortcuts(&self) -> Option<&Browser> {
        self.settings.as_ref()?.shortcuts.as_ref()
    }

    // Called by controls mounted only on the shortcuts page.
    fn browser(&mut self) -> &mut Browser {
        self.settings.as_mut().unwrap().shortcuts.as_mut().unwrap()
    }

    pub(super) fn shortcut_modifiers(
        &mut self,
        event: &ModifiersChangedEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if cx.has_active_drag() {
            // Shift changes the drop operation even at a stationary pointer.
            window.refresh();
        }
        if self
            .shortcuts()
            .is_some_and(|b| !matches!(b.mode, Mode::Browse))
        {
            self.browser().held = chord(&Keystroke {
                modifiers: event.modifiers,
                ..Default::default()
            });
            cx.notify();
        }
    }

    fn save_shortcut(&mut self, keys: &str) {
        let command = self.browser().selected();
        if self.app.preferences.shortcuts.set(command, keys).is_ok() {
            self.app.preferences.save();
            self.browser().browse();
        }
    }

    // Give the user a beat to see the keys they pressed. A new answer
    // can supersede this feedback without waiting for the timer.
    fn mark_correct(done: Command, cx: &Context<Self>) {
        cx.spawn(async move |entity, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(330))
                .await;
            let _ = entity.update(cx, |d, cx| {
                if let Some(b) = d.settings.as_mut().and_then(|p| p.shortcuts.as_mut())
                    && let Mode::Practice(round) = &mut b.mode
                    && round.correct == Some(done)
                {
                    round.correct = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn shortcut_key(&mut self, e: &KeyDownEvent, cx: &Context<Self>) {
        let key = e.keystroke.key.as_str();
        let Some(b) = self
            .settings
            .as_mut()
            .and_then(|page| page.shortcuts.as_mut())
        else {
            return;
        };
        if e.is_held && !(matches!(b.mode, Mode::Browse) && matches!(key, "up" | "down")) {
            return;
        }
        if key == "escape"
            || key == "left" && e.keystroke.modifiers.alt && matches!(b.mode, Mode::Browse)
        {
            self.settings_back();
            return;
        }
        let plain = !e.keystroke.modifiers.modified();
        let keys = chord(&e.keystroke);
        let bindings = &self.app.preferences.shortcuts;
        let cmd = b.selected();
        match &mut b.mode {
            Mode::Record(candidate) => {
                b.function_row = false;
                if plain && key == "enter" {
                    if let Some(keys) = candidate.clone() {
                        self.save_shortcut(&keys);
                    }
                } else if plain && key == "backspace" {
                    *candidate = Some(cmd.default_keys().into());
                } else {
                    *candidate = Some(keys);
                }
            }
            Mode::Practice(drill) => {
                if drill.correct.is_some() && drill.target().is_none() {
                    return;
                }
                if drill.target().is_none() && plain && key == "enter" {
                    b.practice();
                } else if matches!(keys.as_str(), "?" | "⇧ /" | "⇧ ?") {
                    drill.reveal();
                } else {
                    drill.answer(&keys, bindings);
                    if let Some(done) = drill.correct {
                        Self::mark_correct(done, cx);
                    }
                }
            }
            Mode::Browse => {
                let n = b.commands().len();
                let groups = GROUPS.len();
                match if plain { key } else { "" } {
                    "left" => b.change_group((b.group + groups - 1) % groups),
                    "right" => b.change_group((b.group + 1) % groups),
                    "up" => b.choose(b.group, (b.index + n - 1) % n),
                    "down" => b.choose(b.group, (b.index + 1) % n),
                    "p" => b.practice(),
                    "enter" => b.record(),
                    _ => {
                        // Press a known shortcut to locate it without running it.
                        for (group, items) in GROUPS.iter().enumerate() {
                            if let Some(index) = items
                                .commands
                                .iter()
                                .position(|&c| bindings.keys(c) == keys)
                            {
                                b.choose(group, index);
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
}
