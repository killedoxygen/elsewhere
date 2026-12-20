use super::Application;
use crate::model::Model;
use anyhow::{Context, Result};
use gio::{AppInfo, File, prelude::*};
use std::path::Path;

pub type Id = String;

pub(super) fn default_app(path: &Path) -> Option<String> {
    let kind = Model::file_type(path)?;
    Some(
        AppInfo::default_for_type(&kind, false)?
            .display_name()
            .to_string(),
    )
}

pub(super) fn choices(path: &Path, all: bool) -> Vec<Application> {
    // Only inspect an ambiguous file when the user explicitly opens the menu.
    let kind = Model::file_type(path)
        .or_else(|| {
            File::for_path(path)
                .query_info(
                    "standard::content-type",
                    gio::FileQueryInfoFlags::NONE,
                    gio::Cancellable::NONE,
                )
                .ok()
                .and_then(|i| i.content_type())
        })
        .unwrap_or_else(|| "application/octet-stream".into());
    let default = AppInfo::default_for_type(&kind, false);
    let mut seen = std::collections::HashSet::new();
    let apps = if all {
        AppInfo::all()
            .into_iter()
            .filter(|a| a.should_show() && (a.supports_uris() || a.supports_files()))
            .collect()
    } else {
        AppInfo::all_for_type(&kind)
    };
    default
        .iter()
        .cloned()
        .chain(apps)
        .filter_map(|app| {
            let id = app.id()?.to_string();
            if !seen.insert(id.clone()) {
                return None;
            }
            Some(Application {
                id,
                default: default.as_ref().is_some_and(|d| d.equal(&app)),
                name: app.display_name().to_string(),
            })
        })
        .collect()
}

pub fn launch(path: &Path, id: &str) -> Result<()> {
    // Re-resolve the desktop ID. Only GIO interprets Exec fields and D-Bus activation.
    let app = AppInfo::all()
        .into_iter()
        .find(|app| app.id().as_deref() == Some(id))
        .context("This application is no longer installed.")?;
    app.launch(&[File::for_path(path)], gio::AppLaunchContext::NONE)?;
    Ok(())
}
