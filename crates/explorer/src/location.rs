//! Where a folder is: a path on this computer, or a slash-separated path somewhere else.
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Location {
    Local(PathBuf),
    Remote(String),
}

/// Why a name cannot be one component of a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidName(&'static str);

impl std::fmt::Display for InvalidName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for InvalidName {}

/// Paths elsewhere always use forward slashes, even when this computer does not.
pub fn join(parent: &str, name: &str) -> String {
    format!("{}/{name}", parent.trim_end_matches('/'))
}

fn validate_component(name: &str) -> Result<(), InvalidName> {
    if matches!(name, "" | "." | "..") || name.contains(['/', '\0']) {
        return Err(InvalidName("Expected a single file name"));
    }
    Ok(())
}

/// A name this computer can hold.
pub fn validate_name(name: &str) -> Result<(), InvalidName> {
    validate_component(name)?;
    #[cfg(windows)]
    {
        let base = name
            .split('.')
            .next()
            .unwrap()
            .trim_end()
            .to_ascii_uppercase();
        let reserved = matches!(
            base.as_str(),
            "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
        ) || (base.len() == 4
            && (base.starts_with("COM") || base.starts_with("LPT"))
            && base.as_bytes()[3].is_ascii_digit());
        if name.contains(['\\', ':', '<', '>', '"', '|', '?', '*'])
            || name.ends_with([' ', '.'])
            || reserved
        {
            return Err(InvalidName("Unsupported Windows file name"));
        }
    }
    Ok(())
}

impl Location {
    pub fn validate_child(&self, name: &str) -> Result<(), InvalidName> {
        match self {
            Self::Remote(_) => validate_component(name),
            Self::Local(_) => validate_name(name),
        }
    }

    pub fn is_local(&self) -> bool {
        matches!(self, Self::Local(_))
    }

    pub fn label(&self) -> String {
        match self {
            Self::Local(path) => path.display().to_string(),
            Self::Remote(s) => s.clone(),
        }
    }

    /// The last part of the path, or the whole of it at a root.
    pub fn leaf(&self) -> String {
        let path = self.label();
        path.rsplit(['/', '\\'])
            .find(|s| !s.is_empty())
            .unwrap_or(&path)
            .to_owned()
    }

    pub fn parent(&self) -> Option<Self> {
        match self {
            Self::Local(path) => path.parent().map(|p| Self::Local(p.to_owned())),
            Self::Remote(s) => s
                .trim_end_matches('/')
                .rsplit_once('/')
                .map(|(p, _)| Self::Remote(if p.is_empty() { "/".into() } else { p.into() })),
        }
    }

    pub fn child(&self, name: &str) -> Self {
        match self {
            Self::Local(path) => Self::Local(path.join(name)),
            Self::Remote(path) => Self::Remote(join(path, name)),
        }
    }

    /// Follow a relative path of several names, one validated step at a time.
    pub fn descend(&self, relative: &str) -> Result<Self, InvalidName> {
        let mut at = self.clone();
        for name in relative.split('/') {
            at.validate_child(name)?;
            at = at.child(name);
        }
        Ok(at)
    }

    /// What the user typed, read from here. `~` is the home of this place.
    pub fn resolve(&self, input: &str, home: &Self) -> Self {
        if input == "~" {
            return home.clone();
        }
        if let Some(rest) = input.strip_prefix("~/") {
            return home.child(rest);
        }
        match self {
            Self::Remote(_) if input.starts_with('/') => Self::Remote(input.into()),
            _ => self.child(input),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_components_are_posix_and_bounded() {
        let root = Location::Remote("/".into());
        assert!(root.validate_child("data:latest").is_ok());
        #[cfg(windows)]
        assert!(validate_name("data:latest").is_err());
        assert_eq!(root.parent(), None);
        let folder = root.child("é space");
        assert_eq!(folder.label(), "/é space");
        assert_eq!(folder.parent(), Some(root));
        for name in ["..", ".", "", "/tmp", "a/b", "f\0x"] {
            assert!(validate_name(name).is_err());
        }
    }

    #[test]
    fn descending_checks_every_step() {
        let root = Location::Remote("/srv".into());
        assert_eq!(
            root.descend("a/b").unwrap(),
            Location::Remote("/srv/a/b".into())
        );
        assert!(root.descend("a/../b").is_err());
    }
}
