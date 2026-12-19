//! Read and change folders, on this computer and through a session.
use crate::{
    remote::Remote,
    transfer::{Stamp, Version},
};
use anyhow::{Context, Result, bail};
use explorer::{Entry, Kind, Location, join};
use std::path::{Path, PathBuf};

/// What this computer says about one path, without following a link.
pub fn local_entry(path: &Path) -> Result<Entry> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .context("Unsupported local file name")?
        .to_owned();
    let attr = path.symlink_metadata()?;
    let mut entry = Stamp::from_local(&attr).into_entry(name);
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        entry.hidden |= attr.file_attributes() & 2 != 0;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // A hard link shares its inode with other independently selectable names.
        if attr.ino() != 0 && (attr.is_dir() || attr.nlink() == 1) {
            entry.details.file_id = Some((attr.dev(), attr.ino()));
        }
        entry.details.owner = Some(attr.uid());
        entry.details.group = Some(attr.gid());
    }
    entry.details.created = attr.created().ok();
    if entry.kind == Kind::Link {
        entry.target = std::fs::read_link(path)
            .ok()
            .map(|to| to.to_string_lossy().into_owned());
    }
    Ok(entry)
}

pub async fn read_remote(remote: &Remote, path: &str) -> Result<Vec<Entry>> {
    if let Some(provider) = remote.storage() {
        return provider.list(path).await;
    }
    if let Some(lane) = remote.channels.as_ref().and_then(|c| c.lane()) {
        match lane.list(path).await {
            Ok(items) => {
                return items
                    .into_iter()
                    .filter(|f| f.filename != "." && f.filename != "..")
                    .map(|f| remote_entry(f.filename.to_string(), f.attrs))
                    .collect();
            }
            Err(error) if lane.failed(&error) => {} // The primary can repeat a read-only listing.
            Err(error) => return Err(error),
        }
    }
    remote
        .sftp()?
        .read_dir(path)
        .await?
        .map(|item| remote_entry(item.file_name().to_string(), item.metadata()))
        .collect()
}

fn remote_entry(name: String, attr: russh_sftp::protocol::FileAttributes) -> Result<Entry> {
    Location::Remote(String::new()).validate_child(&name)?;
    let mut entry = Stamp::from_sftp(&attr).into_entry(name);
    entry.details.owner = attr.uid;
    entry.details.group = attr.gid;
    if entry.kind == Kind::Folder {
        entry.details.readable = attr.permissions.and_then(folder_access);
    }
    Ok(entry)
}

/// Only give an answer when all three classes agree. SFTP v3 does
/// not tell us the authenticated user's Unix identity or ACL membership.
fn folder_access(bits: u32) -> Option<bool> {
    match bits & 0o555 {
        0o555 => Some(true),
        n if n & 0o444 == 0 || n & 0o111 == 0 => Some(false),
        _ => None,
    }
}

/// Keep the entire optional lookup within one deadline, including stalled requests.
async fn name_targets(remote: &Remote, folder: &str, entries: &mut [Entry]) {
    use futures_util::{StreamExt, stream};
    use tokio::time::{Duration, timeout};

    let Ok(fs) = remote.sftp() else { return };
    let links = entries.iter_mut().filter(|e| e.kind == Kind::Link);
    let lookups = stream::iter(links).for_each_concurrent(16, |entry| async move {
        let path = join(folder, &entry.name);
        let (target, exists) = tokio::join!(fs.read_link(path.clone()), fs.try_exists(path));
        entry.target = target.ok().map(|to| to.to_string());
        entry.details.target_exists = exists.ok();
    });
    let _ = timeout(Duration::from_millis(300), lookups).await;
}

#[cfg(unix)]
fn readable(path: &Path) -> Option<bool> {
    use nix::unistd::{AccessFlags, access};
    match access(path, AccessFlags::R_OK | AccessFlags::X_OK) {
        Ok(()) => Some(true),
        Err(nix::errno::Errno::EACCES) => Some(false),
        Err(_) => None,
    }
}

#[cfg(not(unix))]
fn readable(path: &Path) -> Option<bool> {
    match std::fs::read_dir(path) {
        Ok(_) => Some(true),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Some(false),
        Err(_) => None,
    }
}

pub fn read_local(path: &Path, strict: bool) -> Result<Vec<Entry>> {
    let mut list = Vec::new();
    for item in std::fs::read_dir(path)? {
        let child = item?.path();
        match local_entry(&child) {
            Ok(mut entry) => {
                if !strict {
                    match entry.kind {
                        Kind::Link => entry.details.target_exists = child.try_exists().ok(),
                        Kind::Folder => entry.details.readable = readable(&child),
                        _ => (),
                    }
                }
                list.push(entry);
            }
            Err(err) if strict => return Err(err),
            Err(_) => continue, // Unreadable entries shouldn't prevent browsing.
        }
    }
    Ok(list)
}

/// List a remote path that is already canonical, and say where its links lead.
pub async fn canonical_listing(remote: &Remote, path: String) -> Result<(Location, Vec<Entry>)> {
    let mut entries = read_remote(remote, &path).await?;
    name_targets(remote, &path, &mut entries).await;
    Ok((Location::Remote(path), entries))
}

/// Resolve the location, then list it. A remote location needs its session.
pub async fn list(at: &Location, connection: Option<&Remote>) -> Result<(Location, Vec<Entry>)> {
    match at {
        Location::Local(path) => {
            let path = path.clone();
            tokio::task::spawn_blocking(move || {
                let path = dunce::canonicalize(path)?;
                let entries = read_local(&path, false)?;
                Ok((Location::Local(path), entries))
            })
            .await?
        }
        Location::Remote(path) => {
            let remote = connection.context("Disconnected")?;
            let path = if remote.storage().is_some() {
                crate::remote::storage::canonical(path)?
            } else {
                remote.sftp()?.canonicalize(path.as_str()).await?
            };
            canonical_listing(remote, path).await
        }
    }
}

/// Sort and filter a listing for a folder. Large ones are built off the async workers.
pub async fn prepare(
    prepare: explorer::folder::Prepare,
    path: Location,
    entries: Vec<Entry>,
) -> Result<(Location, Option<Box<explorer::folder::Listing>>)> {
    let small = entries.len() < 1024;
    let build = move || {
        let listing = prepare.build(&path, entries);
        (path, listing)
    };
    Ok(if small {
        build()
    } else {
        tokio::task::spawn_blocking(build).await?
    })
}

/// One change made inside a folder.
#[derive(Clone, Debug)]
pub enum Edit {
    NewFolder(String),
    /// An empty file.
    NewFile(String),
    Rename(String, String),
    /// Remove for good. A folder goes with everything in it.
    Delete(String, Kind),
    /// Take something from another folder of the same place into this one, under the
    /// name it has.
    Take(Location),
}

pub mod bin;
mod removal;
use removal::remove_tree;

/// A successful local edit, with the original identity needed to reverse it.
pub struct Receipt {
    pub path: PathBuf,
    pub version: Version,
    pub previous: Option<PathBuf>,
}

pub async fn edit(dir: &Location, remote: Option<&Remote>, op: Edit) -> Result<Option<Receipt>> {
    for name in match &op {
        Edit::NewFolder(name) | Edit::NewFile(name) | Edit::Delete(name, _) => {
            vec![name.as_str()]
        }
        Edit::Rename(old, new) => vec![old.as_str(), new.as_str()],
        Edit::Take(_) => vec![],
    } {
        dir.validate_child(name)?;
    }
    let exists = || anyhow::anyhow!("A file or folder with that name already exists");
    match dir {
        Location::Local(dir) => {
            let dir = dir.clone();
            return tokio::task::spawn_blocking(move || {
                use std::fs;
                // Keep the edit and its receipt together. Never look up a newly
                // created file by name after dropping its handle.
                let rename = |from: PathBuf, path: PathBuf| {
                    let version = Version::read(&from)?;
                    match renamore::rename_exclusive(&from, &path) {
                        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(exists()),
                        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
                            bail!("That is on another disk. Copy it there, then remove it here.")
                        }
                        other => {
                            other?;
                            Ok(Some(Receipt {
                                path,
                                version,
                                previous: Some(from),
                            }))
                        }
                    }
                };
                match op {
                    Edit::NewFolder(name) => {
                        let path = dir.join(name);
                        fs::create_dir(&path)?;
                        let version = Version::read(&path)?;
                        Ok(Some(Receipt {
                            path,
                            version,
                            previous: None,
                        }))
                    }
                    Edit::NewFile(name) => {
                        let path = dir.join(name);
                        let file = match fs::File::create_new(&path) {
                            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                                return Err(exists());
                            }
                            other => other?,
                        };
                        let version = Version::from_metadata(&file.metadata()?)?;
                        Ok(Some(Receipt {
                            path,
                            version,
                            previous: None,
                        }))
                    }
                    Edit::Rename(old, new) => rename(dir.join(old), dir.join(new)),
                    Edit::Take(Location::Local(from)) => {
                        let target = dir.join(from.file_name().context("Nothing to move")?);
                        anyhow::ensure!(
                            !dir.starts_with(&from),
                            "A folder cannot be moved into itself."
                        );
                        rename(from, target)
                    }
                    Edit::Take(_) => bail!("That is in another place. Copy it instead."),
                    Edit::Delete(name, kind) => {
                        let path = dir.join(name);
                        if kind == Kind::Folder {
                            fs::remove_dir_all(path)?;
                        } else {
                            fs::remove_file(path)?;
                        }
                        Ok(None)
                    }
                }
            })
            .await?;
        }
        Location::Remote(dir) => {
            let remote = remote.context("Disconnected")?;
            let path = |name: &str| join(dir, name);
            let free = |to: String| async move {
                let taken = match remote.storage() {
                    Some(provider) => provider.stat(&to).await?.is_some(),
                    None => remote.sftp()?.try_exists(to.as_str()).await?,
                };
                if taken { Err(exists()) } else { Ok(to) }
            };
            match op {
                Edit::Delete(name, kind) => {
                    remove_tree(remote, &path(&name), kind).await?;
                }
                Edit::Take(Location::Remote(from)) => {
                    let name = from.rsplit('/').next().context("Nothing to move")?;
                    anyhow::ensure!(
                        *dir != from && !dir.starts_with(&format!("{from}/")),
                        "A folder cannot be moved into itself."
                    );
                    let to = free(path(name)).await?;
                    remote.rename(&from, &to).await?;
                }
                Edit::Take(_) => bail!("That is in another place. Copy it instead."),
                Edit::NewFolder(name) => remote.mkdir(&path(&name)).await?,
                Edit::Rename(old, new) => remote.rename(&path(&old), &path(&new)).await?,
                Edit::NewFile(name) => {
                    let to = free(path(&name)).await?;
                    if let Some(provider) = remote.storage() {
                        provider.create(&to).await?;
                    } else {
                        remote.sftp()?.create(to).await?;
                    }
                }
            }
        }
    }
    Ok(None)
}

/// Whether two folders of this computer are on one volume, where moving between them
/// is a rename. When it cannot be told they are taken to be, and the move says why not.
pub fn same_volume(a: &std::path::Path, b: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (std::fs::metadata(a), std::fs::metadata(b)) {
            (Ok(a), Ok(b)) => a.dev() == b.dev(),
            _ => true,
        }
    }
    #[cfg(not(unix))]
    {
        // A drive letter or a share: the first component of an absolute path.
        a.components().next() == b.components().next()
    }
}

#[cfg(test)]
mod tests;
