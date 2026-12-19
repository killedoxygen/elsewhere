//! What the user chose about how the window behaves. Kept apart from activity history,
//! which is optional.
use super::{Node, store};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{
    ops::{Deref, DerefMut},
    path::PathBuf,
};

#[derive(Default)]
pub struct Preferences {
    values: Settings,
    writer: Option<store::Writer<Option<Settings>>>,
}

impl Deref for Preferences {
    type Target = Settings;

    fn deref(&self) -> &Settings {
        &self.values
    }
}

impl DerefMut for Preferences {
    fn deref_mut(&mut self) -> &mut Settings {
        &mut self.values
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub shortcuts: super::shortcuts::Bindings,
    pub dark: Option<bool>,
    /// New folders start with folders listed before files.
    pub folders_first: bool,
    /// New folders start with hidden files shown.
    pub show_hidden: bool,
    /// The shelf of places is shown where the window has room for it.
    pub shelf: bool,
    /// Folders on this computer the user asked to keep on the shelf.
    pub kept: Vec<PathBuf>,
    pub remote_pins: Vec<Node>,
    /// Lists show what kind of thing each entry is.
    pub kind_column: bool,
    /// Lists show who may do what with each entry.
    pub permissions_column: bool,
    /// Deleting here goes to the trash, where it can be put back from.
    pub trash: bool,
    pub welcomed: bool,
    pub reopen_tabs: bool,
    pub reduce_motion: bool,
    /// Check for desktop updates in the background and install on close.
    pub auto_update: bool,
    /// Only newly observed saves of remote working copies may opt into upload.
    pub auto_upload_edits: bool,
    pub verify_copies: bool,
    pub preserve_modified: bool,
    pub max_files: usize,
    pub bandwidth_kib: u64,
    /// Also use the system client for direct addresses. Config aliases and WSL
    /// always delegate to the program that understands their configuration.
    pub system_ssh: bool,
    /// The user asked to see tailnet devices. Nothing is read from Tailscale before that,
    /// and nothing after it is turned off again.
    pub tailnet: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dark: None,
            shortcuts: Default::default(),
            folders_first: true,
            show_hidden: false,
            shelf: true,
            kept: Vec::new(),
            remote_pins: Vec::new(),
            kind_column: false,
            permissions_column: false,
            trash: true,
            welcomed: false,
            reopen_tabs: false,
            reduce_motion: false,
            auto_update: true,
            auto_upload_edits: false,
            verify_copies: false,
            preserve_modified: false,
            max_files: 0,
            bandwidth_kib: 0,
            system_ssh: false,
            tailnet: false,
        }
    }
}

impl Preferences {
    /// Menu indices refer to local pins first, followed by all remote pins.
    pub fn pins(&self) -> impl Iterator<Item = Node> + '_ {
        self.kept
            .iter()
            .cloned()
            .map(Node::Local)
            .chain(self.remote_pins.iter().cloned())
    }

    /// Keep each device's pins in their own slots, even if they are interleaved.
    pub fn move_pin(&mut self, from: &Node, to: &Node) -> bool {
        fn slide<T: Eq>(pins: &mut [T], from: &T, to: &T, same: impl Fn(&T) -> bool) -> bool {
            let index = |node: &T| pins.iter().position(|pin| pin == node);
            let (Some(mut slot), Some(target)) = (index(from), index(to)) else {
                return false;
            };
            let mut next = slot;
            while next != target {
                next = if next < target { next + 1 } else { next - 1 };
                if same(&pins[next]) {
                    pins.swap(slot, next);
                    slot = next;
                }
            }
            true
        }
        if from == to || from.host() != to.host() {
            return false;
        }
        let changed = match (from, to) {
            (Node::Local(a), Node::Local(b)) => slide(&mut self.kept, a, b, |_| true),
            _ => slide(&mut self.remote_pins, from, to, |pin| {
                pin.host() == from.host()
            }),
        };
        if changed {
            self.save();
        }
        changed
    }

    /// The standalone password prompt needs no writer.
    pub fn load() -> Result<Settings> {
        store::read(&store::directory()?.join("ui.json"))
    }

    pub(super) fn open(report: impl Fn(String) + Send + 'static) -> Self {
        Self::open_at(store::directory(), report)
    }

    fn open_at(dir: Result<PathBuf>, report: impl Fn(String) + Send + 'static) -> Self {
        let loaded =
            dir.and_then(|dir| store::read(&dir.join("ui.json")).map(|values| (dir, values)));
        let (dir, values) = match loaded {
            Ok(loaded) => loaded,
            Err(error) => {
                report(format!(
                    "Couldn’t load preferences. Changes won’t be saved this session. {error:#}"
                ));
                return Self::default();
            }
        };
        let writer = store::Writer::new(move |snapshot: Option<Settings>| {
            let Some(values) = snapshot else { return };
            let save = || -> Result<()> {
                let _lock = store::lock(&dir)?;
                let file = dir.join("ui.json");
                // Another window or an external edit may have damaged the file since startup.
                store::read::<Settings>(&file)?;
                store::write(&file, &values)
            };
            if let Err(error) = save() {
                report(format!("Couldn’t save preferences. {error:#}"));
            }
        });
        Self {
            values,
            writer: Some(writer),
        }
    }

    pub fn flip(&mut self, field: fn(&mut Self) -> &mut bool) {
        let option = field(self);
        *option = !*option;
        self.save();
    }

    pub fn save(&self) {
        if let Some(writer) = &self.writer {
            writer.save(|pending| *pending = Some(self.values.clone()));
        }
    }

    pub fn welcome_done(&mut self) {
        if !self.welcomed {
            self.welcomed = true;
            self.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, sync::mpsc};

    #[test]
    fn pins_move_only_within_their_device_and_keep_their_order_on_disk() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut prefs = Preferences::open_at(Ok(dir.path().into()), |s| panic!("{s}"));
        let remote = |host: &str, path: &str| Node::Remote(host.into(), path.into());
        let [a, b, c] = ["a", "b", "c"].map(|s| remote("studio", s));
        let other = remote("archive", "x");
        prefs.remote_pins = vec![a.clone(), other.clone(), b.clone(), c.clone()];
        prefs.kept = vec!["one".into(), "two".into()];
        let [one, two] = ["one", "two"].map(|s| Node::Local(s.into()));
        assert!(!prefs.move_pin(&a, &other));
        assert!(!prefs.move_pin(&a, &one));
        assert!(!prefs.move_pin(&a, &remote("studio", "gone")));
        assert!(prefs.move_pin(&a, &c));
        assert!(prefs.move_pin(&two, &one));
        drop(prefs);
        let saved: Settings = store::read(&dir.path().join("ui.json"))?;
        assert_eq!(saved.remote_pins, [b, other, c, a]);
        assert_eq!(saved.kept, [PathBuf::from("two"), PathBuf::from("one")]);
        Ok(())
    }

    #[test]
    fn missing_preferences_use_defaults_and_flush_the_latest_changes_on_close() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path().join("settings");
        let mut prefs = Preferences::open_at(Ok(dir.clone()), |s| panic!("{s}"));
        prefs.flip(|p| &mut p.shelf);
        prefs.welcome_done();
        drop(prefs);
        let saved: Settings = store::read(&dir.join("ui.json"))?;
        assert!(!saved.shelf && saved.welcomed);
        Ok(())
    }

    #[test]
    fn corrupted_preferences_survive_automatic_saves() -> Result<()> {
        for damaged_at_open in [true, false] {
            let root = tempfile::tempdir()?;
            let file = root.path().join("ui.json");
            if damaged_at_open {
                fs::write(&file, "{")?;
            }
            let (send, errors) = mpsc::channel();
            let mut prefs =
                Preferences::open_at(Ok(root.path().to_owned()), move |s| send.send(s).unwrap());
            if !damaged_at_open {
                fs::write(&file, "{")?;
            }
            prefs.welcome_done();
            drop(prefs);
            let error = errors.try_recv()?;
            assert!(error.contains(if damaged_at_open {
                "load preferences"
            } else {
                "save preferences"
            }));
            assert!(error.contains("ui.json"));
            assert_eq!(fs::read_to_string(&file)?, "{");
        }
        Ok(())
    }
}
