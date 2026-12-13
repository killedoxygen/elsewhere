//! The folders on this computer worth one click.
use crate::{files::Location, ui::icons::Icon};

pub struct Place {
    pub name: &'static str,
    pub icon: Icon,
    pub location: Location,
    /// The whole disk, listed apart from the personal folders.
    pub root: bool,
}

pub fn standard() -> Vec<Place> {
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
                name,
                icon,
                location: Location::Local(path),
                root: false,
            });
        }
    }
    #[cfg(unix)]
    places.push(Place {
        name: "Filesystem",
        icon: Icon::Drive,
        location: Location::Local("/".into()),
        root: true,
    });
    #[cfg(windows)]
    if let Some(path) =
        dirs::home_dir().and_then(|p| p.ancestors().last().map(std::path::Path::to_path_buf))
    {
        places.push(Place {
            name: "System drive",
            icon: Icon::Drive,
            location: Location::Local(path),
            root: true,
        });
    }
    places
}
