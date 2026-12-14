//! Bind the destination before staging. A fresh lookup at commit time would
//! silently authorize a different object, even on a conditional-write service.
use super::{Node, Pool};
use anyhow::{Result, bail, ensure};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Revision {
    Missing,
    // These servers can only check the file attributes before renaming.
    Present,
    Entity(String),
    #[cfg(unix)]
    Local {
        device: u64,
        inode: u64,
        changed: (i64, i64),
    },
    #[cfg(windows)]
    Local(u64),
}

impl Revision {
    pub(super) async fn capture(node: &Node, pool: &Pool, exists: bool) -> Result<Self> {
        if !exists {
            return Ok(Self::Missing);
        }
        match node {
            Node::Remote(_, path) => match node.storage(pool) {
                Some(s) => s.revision(path).await,
                None => Ok(Self::Present),
            },
            Node::Local(path) => {
                let meta = tokio::fs::symlink_metadata(path).await?;
                ensure!(
                    meta.is_file(),
                    "The destination is no longer a regular file."
                );
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    Ok(Self::Local {
                        device: meta.dev(),
                        inode: meta.ino(),
                        changed: (meta.ctime(), meta.ctime_nsec()),
                    })
                }
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    Ok(Self::Local(meta.creation_time()))
                }
                #[cfg(not(any(unix, windows)))]
                Ok(Self::Present)
            }
        }
    }
}

impl Node {
    /// Only a reviewed replacement may overwrite an existing file.
    pub(super) async fn publish(
        &self,
        to: &Self,
        pool: &Pool,
        target: &Revision,
        recoverable: bool,
    ) -> Result<()> {
        let replace = !matches!(target, Revision::Missing);
        match (self, to) {
            (Self::Local(temp), Self::Local(dest)) => {
                if replace {
                    tokio::fs::rename(temp, dest).await?
                } else {
                    let (temp, dest) = (temp.clone(), dest.clone());
                    tokio::task::spawn_blocking(move || renamore::rename_exclusive(temp, dest))
                        .await??;
                }
            }
            (Self::Remote(_, temp), Self::Remote(_, dest)) => {
                if let Some(provider) = self.storage(pool) {
                    return provider.publish(temp, dest, target, recoverable).await;
                }
                let fs = self.fs(pool)?;
                if replace {
                    ensure!(
                        fs.posix_rename(temp.as_str(), dest.as_str()).await?,
                        "This server doesn’t support atomic replacement. Choose Keep both."
                    );
                } else {
                    fs.rename(temp.as_str(), dest.as_str()).await?
                }
            }
            _ => bail!("Temporary files must be on the destination volume"),
        }
        Ok(())
    }
}
