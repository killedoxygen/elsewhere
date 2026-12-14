use super::{Kind, Remote, join, read_remote};
use crate::address::service::Protocol;
use anyhow::{Context, Result, ensure};
use russh_sftp::protocol::FileType;

const DEPTH: usize = 128;

async fn is_folder(remote: &Remote, path: &str) -> Result<bool> {
    Ok(match remote.storage() {
        Some(s) => {
            s.stat(path)
                .await?
                .context("This item no longer exists.")?
                .kind
                == Kind::Folder
        }
        None => remote.sftp()?.symlink_metadata(path).await?.file_type() == FileType::Dir,
    })
}

/// Inspect the entire tree before deleting anything. Never open a former
/// directory through a link, or start emptying a collection we can't remove.
pub(super) async fn remove_tree(remote: &Remote, path: &str, kind: Kind) -> Result<()> {
    let folder = kind == Kind::Folder;
    ensure!(
        !folder
            || !remote
                .storage()
                .is_some_and(|s| s.protocol == Protocol::WebDav),
        "WebDAV does not provide non-recursive folder deletion."
    );
    let mut pending = vec![(path.to_owned(), folder, 0)];
    let mut entries = Vec::new();
    while let Some((path, folder, depth)) = pending.pop() {
        if folder {
            ensure!(depth < DEPTH, "Folder tree exceeds {DEPTH} levels");
            ensure!(
                is_folder(remote, &path).await?,
                "The folder changed. Refresh and try again."
            );
            for child in read_remote(remote, &path).await? {
                explorer::Location::Remote(String::new()).validate_child(&child.name)?;
                pending.push((
                    join(&path, &child.name),
                    child.kind == Kind::Folder,
                    depth + 1,
                ));
            }
        }
        entries.push((path, folder));
    }
    for (path, folder) in entries.into_iter().rev() {
        if let Some(provider) = remote.storage() {
            provider.remove(&path, folder).await?;
        } else if folder {
            remote.sftp()?.remove_dir(path).await?;
        } else {
            remote.sftp()?.remove_file(path).await?;
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};
    use tokio::process::Command;

    #[tokio::test]
    #[ignore = "requires an OpenSSH SFTP subsystem"]
    async fn openssh_remove_tree_checks_depth_and_never_opens_links() -> Result<()> {
        let root = tempfile::tempdir()?;
        let bin =
            std::env::var("SFTP_SERVER").unwrap_or_else(|_| "/usr/lib/openssh/sftp-server".into());
        let (server, _lost) = Remote::start(Command::new(bin)).await?;
        let keep = root.path().join("keep");
        fs::create_dir(&keep)?;
        fs::write(keep.join("original"), "keep")?;
        let tree = root.path().join("tree");
        fs::create_dir(&tree)?;
        symlink(&keep, tree.join("link"))?;
        let name = tree.to_str().unwrap();
        assert!(
            remove_tree(&server, &format!("{name}/link"), Kind::Folder)
                .await
                .is_err()
        );
        let deep = tree.join("a/".repeat(DEPTH));
        fs::create_dir_all(&deep)?;
        fs::write(tree.join("plain"), "file")?;
        let err = remove_tree(&server, name, Kind::Folder).await.unwrap_err();
        assert!(err.to_string().contains("levels"), "{err}");
        assert!(tree.join("plain").exists());
        fs::remove_dir(&deep)?;
        remove_tree(&server, name, Kind::Folder).await?;
        assert!(!tree.exists());
        assert_eq!(fs::read(keep.join("original"))?, b"keep");
        Ok(())
    }
}
