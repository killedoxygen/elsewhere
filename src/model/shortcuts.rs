//! One catalog for dispatch, menu labels, editing and practice.
//! Ctrl represents the platform command modifier. Only overrides go on disk.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub struct Group {
    pub title: &'static str,
    pub commands: &'static [Command],
}

macro_rules! catalog {
    ($($group:literal { $($id:ident: $keys:literal => $name:literal),+ $(,)? })+) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Command { $($($id,)+)+ }
        impl Command {
            fn id(self) -> &'static str { match self { $($(Self::$id => stringify!($id),)+)+ } }
            pub fn default_keys(self) -> &'static str { match self { $($(Self::$id => $keys,)+)+ } }
            pub fn title(self) -> &'static str { match self { $($(Self::$id => $name,)+)+ } }
        }
        pub const GROUPS: &[Group] = &[$(Group {
            title: $group, commands: &[$(Command::$id,)+]
        },)+];
    }
}

catalog! {
    "Transfers" {
        Send: "Ctrl ↵" => "Send to another pane",
        Transfers: "Ctrl J" => "Show transfers",
        Review: "Ctrl ⇧ J" => "Review next transfer or edit",
        Pause: "Ctrl ." => "Pause or resume transfers",
        Compare: "Ctrl ⇧ S" => "Compare folders",
        Twin: "Ctrl G" => "Find the matching file",
        Both: "⇧ Space" => "Preview both versions",
        SavePair: "Ctrl ⇧ D" => "Save folder pair",
    }
    "Panes" {
        Place: "Ctrl T" => "Place a new pane",
        SplitRight: "Ctrl \\" => "Split right",
        SplitDown: "Ctrl ⇧ \\" => "Split down",
        Zoom: "Ctrl ⇧ M" => "Maximize or restore pane",
        Next: "Tab" => "Next pane",
        Previous: "⇧ Tab" => "Previous pane",
        NewTab: "Ctrl ⇧ T" => "New tab",
        OtherTab: "Ctrl K" => "New tab in the other pane",
        Close: "Ctrl W" => "Close tab",
        FirstTab: "Alt 1" => "Go to the first tab",
    }
    "Files" {
        Preview: "Space" => "Preview",
        Edit: "Ctrl E" => "Open in editor",
        Rename: "F2" => "Rename",
        Info: "Ctrl I" => "Info and permissions",
        NewFile: "Ctrl N" => "New file",
        NewFolder: "Ctrl ⇧ N" => "New folder",
        Duplicate: "Ctrl D" => "Duplicate",
        Copy: "Ctrl C" => "Copy",
        Cut: "Ctrl X" => "Cut",
        Paste: "Ctrl V" => "Paste",
        CopyPath: "Ctrl ⇧ C" => "Copy path",
        Delete: "Del" => "Delete",
    }
    "Navigation" {
        GoTo: "Ctrl L" => "Go to a folder",
        Parent: "Alt ↑" => "Up one folder",
        Beside: "Alt ↓" => "Show nearby folders",
        Back: "Alt ←" => "Back",
        Forward: "Alt →" => "Forward",
        Open: "↵" => "Open selection",
        Up: "↑" => "Select previous item",
        Down: "↓" => "Select next item",
        ExtendUp: "⇧ ↑" => "Extend selection up",
        ExtendDown: "⇧ ↓" => "Extend selection down",
        SelectAll: "Ctrl A" => "Select all",
        Jump: "A" => "Jump to a name starting with A",
    }
    "View" {
        Filter: "Ctrl F" => "Filter this folder",
        Find: "Ctrl ⇧ F" => "Search subfolders",
        Hidden: "Ctrl H" => "Show hidden files",
        Refresh: "Ctrl R" => "Refresh",
        List: "Ctrl 1" => "List view",
        Icons: "Ctrl 2" => "Icon view",
        Tree: "Ctrl 3" => "Tree view",
        Columns: "Ctrl 4" => "Column view",
    }
    "Workspace" {
        Shelf: "Ctrl B" => "Toggle sidebar",
        Settings: "Ctrl ," => "Settings",
        Aliases: "Ctrl ⇧ H" => "Show grouped SSH aliases",
        Addresses: "Ctrl I" => "Show connection addresses",
        Menus: "F10" => "Workspace menus",
        SelectionMenu: "⇧ F10" => "Selection menu",
        FolderMenu: "Ctrl ⇧ F10" => "Folder menu",
    }
}

use Command::*;

impl Command {
    pub fn fixed(self) -> Option<&'static str> {
        Some(match self {
            FirstTab => "Use Alt with 1 through 9 to select a tab",
            Jump => "Type the first letters of a name to select it",
            Next | Previous | Open | Up | Down | ExtendUp | ExtendDown => "Standard navigation key",
            _ => return None,
        })
    }
}

fn commands() -> impl Iterator<Item = Command> {
    GROUPS
        .iter()
        .flat_map(|group| group.commands.iter().copied())
}

#[derive(Default, Serialize, Deserialize)]
#[serde(from = "BTreeMap<String, String>")]
pub struct Bindings(BTreeMap<String, String>);

impl From<BTreeMap<String, String>> for Bindings {
    fn from(saved: BTreeMap<String, String>) -> Self {
        let mut bindings = Self::default();
        for cmd in commands() {
            if let Some(keys) = saved.get(cmd.id()) {
                // Ignore obsolete or invalid entries without losing the rest of the map.
                let _ = bindings.set(cmd, keys);
            }
        }
        bindings
    }
}

impl Bindings {
    pub fn keys(&self, cmd: Command) -> &str {
        self.0
            .get(cmd.id())
            .map_or(cmd.default_keys(), String::as_str)
    }

    pub fn label<'a>(&'a self, default: &'a str) -> &'a str {
        if self.0.is_empty() {
            return default;
        }
        commands()
            .find(|c| c.default_keys() == default)
            .map_or(default, |c| self.keys(c))
    }

    pub fn resolve(&self, keys: &str, picker: bool) -> Option<Command> {
        // A folder and the connection picker have independent uses for Ctrl I.
        commands().find(|&c| {
            !matches!((c, picker), (Info, true) | (Addresses, false)) && self.keys(c) == keys
        })
    }

    pub fn check(&self, cmd: Command, keys: &str) -> Result<(), String> {
        if let Some(reason) = cmd.fixed() {
            return Err(reason.into());
        }
        if keys == cmd.default_keys() {
            return Ok(());
        }
        // Keep defaults available for one-click reset, even after remapping.
        if let Some(taken) =
            commands().find(|&c| c != cmd && (c.default_keys() == keys || self.keys(c) == keys))
        {
            return Err(format!("Reserved for “{}”", taken.title()));
        }
        let (prefix, key) = keys.rsplit_once(' ').unwrap_or(("", keys));
        let function = matches!(
            key,
            "F1" | "F2" | "F3" | "F4" | "F5" | "F6" | "F7" | "F8" | "F9" | "F10" | "F11" | "F12"
        );
        let primary = matches!(prefix, "Ctrl" | "Ctrl ⇧" | "Ctrl Alt" | "Ctrl Alt ⇧");
        let printable = matches!(key.as_bytes(), [b'A'..=b'Z' | b'0'..=b'9']);
        if !(primary && (function || printable) || function && prefix.is_empty()) {
            return Err(if cfg!(target_os = "macos") {
                "Use ⌘ with a letter or number, or an F key"
            } else {
                "Use Ctrl with a letter or number, or an F key"
            }
            .into());
        }
        if key == "Q"
            || matches!(
                keys,
                "F5" | "Ctrl Z" | "Ctrl ⇧ Z" | "Ctrl Y" | "Ctrl ⇧ V" | "Ctrl ⇧ X" | "Ctrl ⇧ A"
            )
            || prefix.contains("Alt") && (function || matches!(key, "A" | "C" | "V" | "X"))
        {
            return Err("Reserved by the system or text editing".into());
        }
        Ok(())
    }

    pub fn set(&mut self, cmd: Command, keys: &str) -> Result<(), String> {
        self.check(cmd, keys)?;
        if keys == cmd.default_keys() {
            self.0.remove(cmd.id());
        } else {
            self.0.insert(cmd.id().into(), keys.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_entry_resolves_in_context() {
        let bindings = Bindings::default();
        for cmd in commands() {
            assert_eq!(
                bindings.resolve(cmd.default_keys(), cmd == Addresses),
                Some(cmd)
            );
        }
    }
    #[test]
    fn overrides_round_trip_and_leave_room_for_reset() {
        let mut bindings = Bindings::default();
        bindings.set(Info, "Ctrl U").unwrap();
        let s = serde_json::to_string(&bindings).unwrap();
        let mut saved: Bindings = serde_json::from_str(&s).unwrap();
        assert_eq!(saved.resolve("Ctrl I", true), Some(Addresses));
        assert_eq!(saved.resolve("Ctrl I", false), None);
        assert_eq!(saved.label("Ctrl I"), "Ctrl U");
        for bad in ["Ctrl I", "Ctrl U", "Ctrl Q", "Q", "Esc", "Ctrl C", "F5"] {
            assert!(saved.set(Delete, bad).is_err());
        }
        saved.set(Info, Info.default_keys()).unwrap();
        assert_eq!(serde_json::to_string(&saved).unwrap(), "{}");
    }
}
