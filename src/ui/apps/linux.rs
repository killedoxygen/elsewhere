use super::{Application, Artwork, Icons, Opener};
use crate::model::Model;
use anyhow::{Context, Result};
use gio::{AppInfo, File, prelude::*};
use std::path::Path;

pub type Id = String;

pub(super) fn default_app(path: &Path, icons: &Icons) -> Option<Opener> {
    let kind = Model::file_type(path)?;
    describe(&AppInfo::default_for_type(&kind, false)?, icons)
}

fn describe(app: &AppInfo, icons: &Icons) -> Option<Opener> {
    let icon = icons.get(&app.id()?, || artwork(&icon_path(app.icon()?)?));
    Some(Opener {
        name: app.display_name().to_string().into(),
        icon,
    })
}

fn artwork(path: &Path) -> Option<Artwork> {
    // Desktop themes often ship 512px SVGs. Rasterize at badge resolution
    // once, so opening the list of all applications stays small.
    let meta = path.metadata().ok()?;
    if !meta.is_file() || meta.len() > 4 * 1024 * 1024 {
        return None;
    }
    if path.extension()?.eq_ignore_ascii_case("svg") {
        use gpui::{DevicePixels, SvgRenderer, SvgSize, size};
        static RENDERER: std::sync::LazyLock<SvgRenderer> =
            std::sync::LazyLock::new(|| SvgRenderer::new(std::sync::Arc::new(())));
        let tree = RENDERER.parse_svg(&std::fs::read(path).ok()?).ok()?;
        return RENDERER
            .render_parsed(
                &tree,
                SvgSize::ExactSize(size(DevicePixels(48), DevicePixels(48))),
            )
            .ok();
    }
    Some(kit::image_frame(
        image::open(path).ok()?.thumbnail(48, 48).into_rgba8(),
    ))
}

fn icon_path(icon: gio::Icon) -> Option<std::path::PathBuf> {
    if let Some(file) = icon.downcast_ref::<gio::FileIcon>() {
        return file.file().path();
    }
    let themed = icon.downcast_ref::<gio::ThemedIcon>()?;
    let theme = gio::SettingsSchemaSource::default()
        .and_then(|s| s.lookup("org.gnome.desktop.interface", true))
        .filter(|s| s.has_key("icon-theme"))
        .map(|s| {
            gio::Settings::new_full(&s, gio::SettingsBackend::NONE, None).string("icon-theme")
        });
    themed.names().iter().find_map(|name| {
        freedesktop_icons::lookup(name)
            .with_size(48)
            .with_theme(theme.as_deref().unwrap_or("hicolor"))
            .with_cache()
            .find()
    })
}

pub(super) fn choices(path: &Path, all: bool, icons: &Icons) -> Vec<Application> {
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
                opener: describe(&app, icons)?,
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
