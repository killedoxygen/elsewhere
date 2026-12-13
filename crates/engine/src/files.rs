//! Read and change folders, on this computer and through a session.
use crate::remote::Remote;
use anyhow::{Context, Result, bail};
use explorer::{Entry, Kind, Location, join};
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
    })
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
    })
}

/// Keep the entire optional lookup within one deadline, including stalled requests.
async fn name_targets(remote: &Remote, folder: &str, entries: &mut [Entry]) {
    use futures_util::{StreamExt, stream};
    use tokio::time::{Duration, timeout};

    let Ok(fs) = remote.sftp() else { return };
    let links = entries.iter_mut().filter(|e| e.kind == Kind::Link);
    let lookups = stream::iter(links).for_each_concurrent(16, |entry| async move {
        entry.target = fs
            .read_link(join(folder, &entry.name))
            .await
            .ok()
            .map(|to| to.to_string());
    });
    let _ = timeout(Duration::from_millis(300), lookups).await;
}

pub fn read_local(path: &Path, strict: bool) -> Result<Vec<Entry>> {
    let mut list = Vec::new();
    for item in std::fs::read_dir(path)? {
        match local_entry(&item?.path()) {
            Ok(entry) => list.push(entry),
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

#[derive(Clone, Debug)]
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
            let remote = remote.context("Disconnected")?;
            let path = |name: &str| join(dir, name);
            if let Some(provider) = remote.storage() {
                return match op {
                    Edit::NewFolder(name) => provider.mkdir(&path(&name)).await,
                    Edit::Rename(old, new) => {
                        provider.rename(&path(&old), &path(&new), false).await
                    }
                    Edit::Delete(name, kind) => {
                        provider.remove(&path(&name), kind == Kind::Folder).await
                    }
                };
            }
            let fs = remote.sftp()?;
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
mod tests;
