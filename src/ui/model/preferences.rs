use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// UI preferences live separately from optional activity history.
#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
    pub dark: Option<bool>,
    pub welcomed: bool,
    pub reduce_motion: bool,
    pub verify_copies: bool,
    pub bandwidth_kib: u64,
    /// Also use the system client for direct addresses. Config aliases and WSL
    /// always delegate to the program that understands their configuration.
    pub system_ssh: bool,
    /// The user asked to see tailnet devices. Nothing is read from Tailscale before that,
    /// and nothing after it is turned off again.
    pub tailnet: bool,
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
