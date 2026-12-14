//! Read and change folders, on this computer and through a session.
use crate::remote::Remote;
use anyhow::{Context, Result, bail};
use explorer::{Details, Entry, Kind, Location, join};
use russh_sftp::protocol::FileType;
use std::path::Path;

/// What this computer says about one path, without following a link.
pub fn local_entry(path: &Path) -> Result<Entry> {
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
    let target = (kind == Kind::Link)
        .then(|| std::fs::read_link(path).ok())
        .flatten()
        .map(|to| to.to_string_lossy().into_owned());
    Ok(Entry {
        name,
        kind,
        size: attr.len(),
        modified: attr.modified().ok(),
        hidden,
        target,
        permissions: local_permissions(&attr),
        details: Details {
            #[cfg(unix)]
            owner: Some(std::os::unix::fs::MetadataExt::uid(&attr)),
            #[cfg(unix)]
            group: Some(std::os::unix::fs::MetadataExt::gid(&attr)),
            created: attr.created().ok(),
            ..Default::default()
        },
    })
}

#[cfg(unix)]
fn local_permissions(attr: &std::fs::Metadata) -> Option<u32> {
    Some(std::os::unix::fs::PermissionsExt::mode(&attr.permissions()) & 0o777)
}
#[cfg(not(unix))]
fn local_permissions(_: &std::fs::Metadata) -> Option<u32> {
    None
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
    let kind = match attr.file_type() {
        FileType::Dir => Kind::Folder,
        FileType::File => Kind::File,
        FileType::Symlink => Kind::Link,
        FileType::Other => Kind::Other,
    };
    Ok(Entry {
        hidden: name.starts_with('.'),
        name,
        kind,
        size: attr.len(),
        modified: attr.modified().ok(),
        target: None,
        details: Details {
            owner: attr.uid,
            group: attr.gid,
            readable: (kind == Kind::Folder)
                .then(|| folder_access(attr.permissions?))
                .flatten(),
            ..Default::default()
        },
        permissions: attr.permissions.map(|bits| bits & 0o777),
    })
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
    /// Move to this computer's trash, where it can be put back from.
    Trash(String),
    /// Take something from another folder of the same place into this one, under the
    /// name it has.
    Take(Location),
}

mod removal;
use removal::remove_tree;

pub async fn edit(dir: &Location, remote: Option<&Remote>, op: Edit) -> Result<()> {
    for name in match &op {
        Edit::NewFolder(name) | Edit::NewFile(name) | Edit::Delete(name, _) | Edit::Trash(name) => {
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
            use tokio::fs;
            // A separate exists check races with other file managers.
            let rename = |from: std::path::PathBuf, to: std::path::PathBuf| async move {
                let result =
                    tokio::task::spawn_blocking(move || renamore::rename_exclusive(from, to))
                        .await?;
                match result {
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(exists()),
                    Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
                        bail!("That is on another disk. Copy it there, then remove it here.")
                    }
                    other => Ok(other?),
                }
            };
            match op {
                Edit::NewFolder(name) => fs::create_dir(dir.join(name)).await?,
                Edit::NewFile(name) => {
                    let made = fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(dir.join(name))
                        .await;
                    match made {
                        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                            return Err(exists());
                        }
                        other => drop(other?),
                    }
                }
                Edit::Rename(old, new) => rename(dir.join(old), dir.join(new)).await?,
                Edit::Take(Location::Local(from)) => {
                    let name = from.file_name().context("Nothing to move")?.to_owned();
                    anyhow::ensure!(
                        !dir.starts_with(&from),
                        "A folder cannot be moved into itself."
                    );
                    rename(from, dir.join(name)).await?
                }
                Edit::Take(_) => bail!("That is in another place. Copy it instead."),
                Edit::Delete(name, Kind::Folder) => fs::remove_dir_all(dir.join(name)).await?,
                Edit::Delete(name, _) => fs::remove_file(dir.join(name)).await?,
                Edit::Trash(name) => {
                    let path = dir.join(name);
                    tokio::task::spawn_blocking(move || trash::delete(path)).await??
                }
            }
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
                    return remove_tree(remote, &path(&name), kind).await;
                }
                Edit::Trash(_) => bail!("Only this computer has a trash."),
                Edit::Take(Location::Remote(from)) => {
                    let name = from.rsplit('/').next().context("Nothing to move")?;
                    anyhow::ensure!(
                        *dir != from && !dir.starts_with(&format!("{from}/")),
                        "A folder cannot be moved into itself."
                    );
                    let to = free(path(name)).await?;
                    return match remote.storage() {
                        Some(provider) => {
                            provider
                                .rename(
                                    &from,
                                    &to,
                                    &crate::transfer::publication::Revision::Missing,
                                )
                                .await
                        }
                        None => Ok(remote.sftp()?.rename(from, to).await?),
                    };
                }
                Edit::Take(_) => bail!("That is in another place. Copy it instead."),
                _ => (),
            }
            if let Some(provider) = remote.storage() {
                return match op {
                    Edit::NewFolder(name) => provider.mkdir(&path(&name)).await,
                    Edit::Rename(old, new) => {
                        provider
                            .rename(
                                &path(&old),
                                &path(&new),
                                &crate::transfer::publication::Revision::Missing,
                            )
                            .await
                    }
                    Edit::NewFile(name) => provider.create(&free(path(&name)).await?).await,
                    _ => unreachable!("handled above"),
                };
            }
            let fs = remote.sftp()?;
            match op {
                Edit::NewFolder(name) => fs.create_dir(path(&name)).await?,
                Edit::NewFile(name) => {
                    let to = free(path(&name)).await?;
                    fs.create(to).await?;
                }
                Edit::Rename(old, new) => fs.rename(path(&old), path(&new)).await?,
                _ => unreachable!("handled above"),
            }
        }
    }
    Ok(())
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

/// Put back what was last moved to the trash from these paths. Not every system can.
pub fn restore(paths: &[std::path::PathBuf]) -> Result<()> {
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    {
        let items: Vec<_> = trash::os_limited::list()?
            .into_iter()
            .filter(|item| paths.contains(&item.original_path()))
            .collect();
        anyhow::ensure!(!items.is_empty(), "It is no longer in the trash.");
        // Only the newest of each path: an older one of the same name stays binned.
        let mut newest = std::collections::HashMap::new();
        for item in items {
            let slot = newest
                .entry(item.original_path())
                .or_insert_with(|| item.clone());
            if item.time_deleted > slot.time_deleted {
                *slot = item;
            }
        }
        anyhow::ensure!(
            paths.iter().all(|path| newest.contains_key(path)),
            "Some items are no longer in the trash."
        );
        for path in newest.keys() {
            match path.symlink_metadata() {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(e) => return Err(e.into()),
                Ok(_) => bail!("A file or folder already exists at {}.", path.display()),
            }
        }
        trash::os_limited::restore_all(newest.into_values())?;
        Ok(())
    }
    #[cfg(not(any(target_os = "windows", all(unix, not(target_os = "macos")))))]
    {
        let _ = paths;
        bail!("Open the Trash to put it back.")
    }
}

/// Whether this system can put back what it moved to the trash.
pub const CAN_RESTORE: bool = cfg!(any(
    target_os = "windows",
    all(unix, not(target_os = "macos"))
));

#[cfg(test)]
mod tests;
