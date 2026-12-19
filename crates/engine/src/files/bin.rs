//! Native Trash receipts. A path and a deletion time alone can match several items.
use anyhow::{Context, Result};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_os = "macos", derive(serde::Serialize, serde::Deserialize))]
pub struct Item {
    pub path: PathBuf,
    pub deleted: i64,
    id: OsString,
    // Both the Trash filename and the inode can be reused after a restore.
    #[cfg(unix)]
    key: (u64, u64, i64, i64),
}

#[cfg(unix)]
fn key(path: &Path) -> std::io::Result<(u64, u64, i64, i64)> {
    use std::os::unix::fs::MetadataExt;
    let m = path.symlink_metadata()?;
    Ok((m.dev(), m.ino(), m.ctime(), m.ctime_nsec()))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn payload(id: &std::ffi::OsStr) -> Option<PathBuf> {
    // Freedesktop pairs info/<id>.trashinfo with files/<id>.
    let info = Path::new(id);
    if info.extension()? != "trashinfo" {
        return None;
    }
    let name = Path::new(info.file_stem()?).file_name()?;
    Some(info.parent()?.parent()?.join("files").join(name))
}

pub fn list() -> Result<Vec<Item>> {
    #[cfg(target_os = "macos")]
    let mut items = receipts(&[])?;
    #[cfg(not(target_os = "macos"))]
    let mut items: Vec<_> = trash::os_limited::list()?
        .into_iter()
        .filter_map(|row| {
            let path = row.original_path();
            if !path.is_absolute() || path.file_name().is_none() {
                return None;
            }
            Some(Item {
                path,
                deleted: row.time_deleted,
                #[cfg(unix)]
                key: key(&payload(&row.id)?).ok()?,
                id: row.id,
            })
        })
        .collect();
    items.sort_unstable_by_key(|i| std::cmp::Reverse(i.deleted));
    Ok(items)
}

pub fn put(path: &Path) -> Result<Item> {
    put_many(&[path.into()]).pop().unwrap()
}

/// Return one outcome per input, including partial successes. The native
/// delete API doesn't return IDs, so take two snapshots for the whole batch.
#[cfg(not(target_os = "macos"))]
pub fn put_many(paths: &[PathBuf]) -> Vec<Result<Item>> {
    use std::collections::{HashMap, HashSet};
    let before: HashSet<_> = match trash::os_limited::list() {
        Ok(rows) => rows.into_iter().map(|row| row.id).collect(),
        Err(e) => return paths.iter().map(|_| Err(anyhow::anyhow!("{e}"))).collect(),
    };
    let moved: Vec<Result<_>> = paths
        .iter()
        .map(|path| {
            // Canonicalize only the parent, exactly as the Trash API does for links.
            let path = dunce::canonicalize(path.parent().context("Cannot trash a volume")?)?
                .join(path.file_name().context("Missing filename")?);
            trash::delete(&path)?;
            Ok(path)
        })
        .collect();
    let mut added = HashMap::new();
    let after = match list() {
        Ok(items) => items,
        Err(e) => {
            return moved
                .into_iter()
                .map(|r| r.and_then(|_| anyhow::bail!("Moved to Trash. Cannot read it back: {e}")))
                .collect();
        }
    };
    for item in after {
        if !before.contains(&item.id) {
            // A second new entry for the same path means a concurrent deletion.
            added
                .entry(item.path.clone())
                .and_modify(|slot| *slot = None)
                .or_insert(Some(item));
        }
    }
    moved
        .into_iter()
        .map(|path| {
            added
                .remove(&path?)
                .flatten()
                .context("Moved to Trash. Open the system Trash to locate the exact item.")
        })
        .collect()
}

// macOS returns the actual URL but has no corresponding list of original
// paths. Keep only the receipts for items this application put there.
#[cfg(target_os = "macos")]
fn receipts(add: &[Item]) -> Result<Vec<Item>> {
    use crate::store;
    let dir = store::directory()?.join("trash");
    let _guard = store::lock(&dir)?;
    let file = dir.join("trash.json");
    let mut saved: Vec<Item> = store::read(&file)?;
    let count = saved.len();
    let mut visible = Vec::new();
    saved.retain(|item| {
        let path = Path::new(&item.id);
        match key(path) {
            Ok(k) if k == item.key => {
                visible.push(item.clone());
                true
            }
            // Keep receipts on an unplugged disk until it is visible again.
            Err(_) => path.parent().is_some_and(|p| !p.is_dir()),
            _ => false,
        }
    });
    if saved.len() != count || !add.is_empty() {
        saved.extend_from_slice(add);
        store::write(&file, &saved)?;
    }
    Ok(visible)
}

#[cfg(target_os = "macos")]
pub fn put_many(paths: &[PathBuf]) -> Vec<Result<Item>> {
    use objc2_foundation::{NSFileManager, NSURL};
    let manager = NSFileManager::defaultManager();
    let moved: Vec<Result<Item>> = paths
        .iter()
        .map(|path| {
            anyhow::ensure!(
                path.is_absolute() && path.file_name().is_some(),
                "Invalid Trash path"
            );
            let url = NSURL::from_path(path, path.symlink_metadata()?.is_dir(), None)
                .context("Invalid file URL")?;
            anyhow::ensure!(
                url.to_file_path().as_ref() == Some(path),
                "File URL changed the path"
            );
            let mut result = None;
            manager
                .trashItemAtURL_resultingItemURL_error(&url, Some(&mut result))
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            let location = result
                .and_then(|url| url.to_file_path())
                .context("Moved to Trash. Open Finder to locate the item.")?;
            Ok(Item {
                path: path.clone(),
                deleted: chrono::Utc::now().timestamp(),
                key: key(&location).context("Moved to Trash. Open Finder to restore the item.")?,
                id: location.into_os_string(),
            })
        })
        .collect();
    // A settings write failure must not discard the in-session Undo receipt.
    let _ = receipts(&moved.iter().flatten().cloned().collect::<Vec<_>>());
    moved
}

pub fn restore(item: &Item) -> Result<()> {
    #[cfg(unix)]
    {
        #[cfg(target_os = "macos")]
        let from = PathBuf::from(&item.id);
        #[cfg(not(target_os = "macos"))]
        let from = payload(&item.id).context("Invalid Trash entry")?;
        anyhow::ensure!(key(&from)? == item.key, "This Trash item has changed.");
        // Atomic even if a file or dangling link appears during restoration.
        renamore::rename_exclusive(from, &item.path)
            .with_context(|| format!("Cannot restore {}", item.path.display()))?;
        #[cfg(not(target_os = "macos"))]
        let _ = std::fs::remove_file(&item.id);
        #[cfg(target_os = "macos")]
        let _ = receipts(&[]);
    }
    #[cfg(windows)]
    {
        let entry = trash::os_limited::list()?
            .into_iter()
            .find(|row| {
                row.id == item.id
                    && row.time_deleted == item.deleted
                    && row.original_path() == item.path
            })
            .context("The item is no longer in the Recycle Bin.")?;
        match item.path.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
            Ok(_) => anyhow::bail!("{} already exists.", item.path.display()),
        }
        trash::os_limited::restore_all([entry])?;
    }
    Ok(())
}
