//! The folders on this computer worth one click.
use kit::Icon;
use std::path::PathBuf;

pub struct Place {
    pub name: gpui::SharedString,
    pub icon: Icon,
    pub path: PathBuf,
    /// The whole disk, listed apart from the personal folders.
    pub root: bool,
}

/// The usual places, then the folders the user asked to keep.
pub fn all(kept: &[PathBuf]) -> Vec<Place> {
    let mut places = standard();
    let at = places
        .iter()
        .position(|place| place.root)
        .unwrap_or(places.len());
    for (i, path) in kept.iter().enumerate() {
        if places.iter().any(|place| &place.path == path) {
            continue;
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        places.insert(
            at + i.min(places.len() - at),
            Place {
                name: name.into(),
                icon: Icon::Folder,
                path: path.clone(),
                root: false,
            },
        );
    }
    places
}

fn standard() -> Vec<Place> {
    let mut places = Vec::new();
    for (name, icon, path) in [
        ("Home", Icon::Home, dirs::home_dir()),
        ("Desktop", Icon::Desktop, dirs::desktop_dir()),
        ("Documents", Icon::Documents, dirs::document_dir()),
        ("Downloads", Icon::Downloads, dirs::download_dir()),
        ("Pictures", Icon::Pictures, dirs::picture_dir()),
    ] {
        if let Some(path) = path
            && path.is_dir()
        {
            places.push(Place {
                name: name.into(),
                icon,
                path,
                root: false,
            });
        }
    }
    #[cfg(unix)]
    places.push(Place {
        name: "Filesystem".into(),
        icon: Icon::Drive,
        path: "/".into(),
        root: true,
    });
    #[cfg(windows)]
    if let Some(path) =
        dirs::home_dir().and_then(|p| p.ancestors().last().map(std::path::Path::to_path_buf))
    {
        places.push(Place {
            name: "System drive".into(),
            icon: Icon::Drive,
            path,
            root: true,
        });
    }
    places
}
