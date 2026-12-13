use crate::remote::Remote;
use anyhow::{Context, Result, bail, ensure};
use russh_sftp::protocol::FileType;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Folder,
    File,
    Link,
    Other,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub hidden: bool,
}

impl Entry {
    pub fn from_local(path: &Path) -> Result<Self> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .context("Unsupported local file name")?
            .to_owned();
        let attr = path.symlink_metadata()?;
        let kind = if attr.is_dir() {
            Kind::Folder
        } else if attr.is_file() {
            Kind::File
        } else if attr.is_symlink() {
            Kind::Link
        } else {
            Kind::Other
        };
        let hidden = name.starts_with('.');
        #[cfg(windows)]
        let hidden = hidden || {
            use std::os::windows::fs::MetadataExt;
            attr.file_attributes() & 2 != 0
        };
        Ok(Self {
            name,
            kind,
            size: attr.len(),
            modified: attr.modified().ok(),
            hidden,
        })
    }
}

// SFTP paths always use forward slashes, even on a Windows client.
pub fn remote_join(parent: &str, name: &str) -> String {
    format!("{}/{name}", parent.trim_end_matches('/'))
}

fn validate_component(name: &str) -> Result<()> {
    ensure!(
        !matches!(name, "" | "." | "..") && !name.contains(['/', '\0']),
        "Expected a single file name"
    );
    Ok(())
}

pub fn validate_name(name: &str) -> Result<()> {
    validate_component(name)?;
    #[cfg(windows)]
    {
        let base = name
            .split('.')
            .next()
            .unwrap()
            .trim_end()
            .to_ascii_uppercase();
        ensure!(
            !name.contains(['\\', ':', '<', '>', '"', '|', '?', '*'])
                && !name.ends_with([' ', '.'])
                && !matches!(
                    base.as_str(),
                    "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
                )
                && !(base.len() == 4
                    && (base.starts_with("COM") || base.starts_with("LPT"))
                    && base.as_bytes()[3].is_ascii_digit()),
            "Unsupported Windows file name"
        );
    }
    Ok(())
}

pub async fn read_remote(remote: &Remote, path: &str) -> Result<Vec<Entry>> {
    let dir = remote.sftp.read_dir(path).await?;
    dir.map(|item| {
        let name = item.file_name();
        validate_component(&name)?;
        let kind = match item.file_type() {
            FileType::Dir => Kind::Folder,
            FileType::File => Kind::File,
            FileType::Symlink => Kind::Link,
            FileType::Other => Kind::Other,
        };
        let attr = item.metadata();
        Ok(Entry {
            hidden: name.starts_with('.'),
            name,
            kind,
            size: attr.len(),
            modified: attr.modified().ok(),
        })
    })
    .collect()
}

pub fn read_local(path: &Path, strict: bool) -> Result<Vec<Entry>> {
    let mut list = Vec::new();
    for item in std::fs::read_dir(path)? {
        match Entry::from_local(&item?.path()) {
            Ok(entry) => list.push(entry),
            Err(err) if strict => return Err(err),
            Err(_) => continue, // Unreadable entries shouldn't prevent browsing.
        }
    }
    Ok(list)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    Local(PathBuf),
    Remote(String),
}

impl Location {
    pub fn validate_child(&self, name: &str) -> Result<()> {
        match self {
            Self::Remote(_) => validate_component(name),
            Self::Local(_) => validate_name(name),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Local(path) => path.display().to_string(),
            Self::Remote(s) => s.clone(),
        }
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
            Self::Remote(path) => Self::Remote(remote_join(path, name)),
        }
    }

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

    pub async fn list(&self, connection: Option<&Remote>) -> Result<(Self, Vec<Entry>)> {
        match self {
            Self::Local(path) => {
                let path = path.clone();
                tokio::task::spawn_blocking(move || {
                    let path = dunce::canonicalize(path)?;
                    let entries = read_local(&path, false)?;
                    Ok((Self::Local(path), entries))
                })
                .await?
            }
            Self::Remote(path) => {
                let remote = connection.context("Disconnected")?;
                let path = remote.sftp.canonicalize(path.as_str()).await?;
                let entries = read_remote(remote, &path).await?;
                Ok((Self::Remote(path), entries))
            }
        }
    }
}

#[derive(Debug)]
pub enum Edit {
    NewFolder(String),
    Rename(String, String),
    Delete(String, Kind),
}

pub async fn edit(dir: &Location, remote: Option<&Remote>, op: Edit) -> Result<()> {
    for name in match &op {
        Edit::NewFolder(name) | Edit::Delete(name, _) => vec![name],
        Edit::Rename(old, new) => vec![old, new],
    } {
        dir.validate_child(name)?;
    }
    match dir {
        Location::Local(dir) => {
            use tokio::fs;
            match op {
                Edit::NewFolder(name) => fs::create_dir(dir.join(name)).await?,
                Edit::Rename(old, new) => {
                    let (from, to) = (dir.join(old), dir.join(new));
                    // A separate exists check races with other file managers.
                    let result =
                        tokio::task::spawn_blocking(move || renamore::rename_exclusive(from, to))
                            .await?;
                    if let Err(e) = result {
                        if e.kind() == std::io::ErrorKind::AlreadyExists {
                            bail!("A file or folder with that name already exists");
                        }
                        return Err(e.into());
                    }
                }
                Edit::Delete(name, Kind::Folder) => fs::remove_dir(dir.join(name)).await?,
                Edit::Delete(name, _) => fs::remove_file(dir.join(name)).await?,
            }
        }
        Location::Remote(dir) => {
            let fs = &remote.context("Disconnected")?.sftp;
            let path = |name: &str| remote_join(dir, name);
            match op {
                Edit::NewFolder(name) => fs.create_dir(path(&name)).await?,
                Edit::Rename(old, new) => fs.rename(path(&old), path(&new)).await?,
                Edit::Delete(name, Kind::Folder) => fs.remove_dir(path(&name)).await?,
                Edit::Delete(name, _) => fs.remove_file(path(&name)).await?,
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn concurrent_renames_do_not_replace_each_other() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let folder = Location::Local(tmp.path().to_owned());
        std::fs::write(tmp.path().join("first"), "one")?;
        std::fs::write(tmp.path().join("second"), "two")?;
        let rename = |from: &str| edit(&folder, None, Edit::Rename(from.into(), "result".into()));
        let (first, second) = tokio::join!(rename("first"), rename("second"));
        assert_ne!(first.is_ok(), second.is_ok());
        let (contents, remaining) = if first.is_ok() {
            ("one", "second")
        } else {
            ("two", "first")
        };
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("result"))?,
            contents
        );
        assert!(tmp.path().join(remaining).exists());
        Ok(())
    }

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
}
