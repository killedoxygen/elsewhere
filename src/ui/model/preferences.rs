use eframe::egui;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Store only UI preferences. Hostnames and addresses are session data.
#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
    pub welcomed: bool,
    pub reduce_motion: bool,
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

    pub fn apply_motion(&self, ctx: &egui::Context) {
        ctx.clear_animations();
        ctx.all_styles_mut(|s| {
            s.animation_time = if self.reduce_motion { 0. } else { 0.11 };
        });
    }
}
