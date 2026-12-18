//! What the user chose about how the window behaves. Kept apart from activity history,
//! which is optional.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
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
    pub remote_pins: Vec<super::Node>,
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

impl Default for Preferences {
    fn default() -> Self {
        Self {
            dark: None,
            shortcuts: Default::default(),
            folders_first: true,
            show_hidden: false,
            shelf: false,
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
    fn path() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join("elsewhere").join("ui.json"))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    pub fn flip(&mut self, field: fn(&mut Self) -> &mut bool) {
        let option = field(self);
        *option = !*option;
        self.save();
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        let Some(dir) = path.parent() else { return };
        if std::fs::create_dir_all(dir).is_ok()
            && let Ok(mut tmp) = tempfile::NamedTempFile::new_in(dir)
            && serde_json::to_writer(&mut tmp, self).is_ok()
        {
            let _ = tmp.persist(path);
        }
    }

    pub fn welcome_done(&mut self) {
        if !self.welcomed {
            self.welcomed = true;
            self.save();
        }
    }
}
