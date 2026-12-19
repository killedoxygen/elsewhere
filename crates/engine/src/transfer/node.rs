//! Paths carry their host even when the visible panes switch.
use crate::{files, remote::Remote};
use anyhow::{Context, Result, bail};
use explorer::{Entry, Kind, Location};
use russh_sftp::{client::SftpSession, protocol::FileType};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc, time::SystemTime};

pub type Pool = BTreeMap<String, Arc<Remote>>;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Node {
    Local(PathBuf),
    Remote(String, String),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub kind: Kind,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub mode: Option<u32>,
}

impl Stamp {
    pub fn from_entry(entry: &Entry) -> Self {
        Self {
            kind: entry.kind,
            size: entry.size,
            modified: entry.modified,
            mode: entry.permissions,
        }
    }

    pub(crate) fn into_entry(self, name: String) -> Entry {
        Entry {
            size: self.size,
            modified: self.modified,
            permissions: self.mode,
            ..Entry::new(name, self.kind)
        }
    }

    pub(crate) fn from_local(m: &std::fs::Metadata) -> Self {
        let kind = if m.is_dir() {
            Kind::Folder
        } else if m.is_file() {
            Kind::File
        } else if m.is_symlink() {
            Kind::Link
        } else {
            Kind::Other
        };
        #[cfg(unix)]
        let mode = Some(std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o777);
        #[cfg(not(unix))]
        let mode = None;
        Self {
            kind,
            size: m.len(),
            modified: m.modified().ok(),
            mode,
        }
    }

    pub(crate) fn from_sftp(m: &russh_sftp::protocol::FileAttributes) -> Self {
        let kind = match m.file_type() {
            FileType::Dir => Kind::Folder,
            FileType::File => Kind::File,
            FileType::Symlink => Kind::Link,
            _ => Kind::Other,
        };
        Self {
            kind,
            size: m.len(),
            modified: m.modified().ok(),
            mode: m.permissions.map(|p| p & 0o777),
        }
    }
}

impl Node {
    pub fn from_location(path: &Location, host: &str) -> Self {
        match path {
            Location::Local(p) => Self::Local(p.clone()),
            Location::Remote(p) => Self::Remote(host.into(), p.clone()),
        }
    }
    pub fn location(&self) -> Location {
        match self {
            Self::Local(p) => Location::Local(p.clone()),
            Self::Remote(_, p) => Location::Remote(p.clone()),
        }
    }
    pub fn host(&self) -> Option<&str> {
        match self {
            Self::Local(_) => None,
            Self::Remote(h, _) => Some(h),
        }
    }
    pub fn label(&self) -> String {
        match self {
            Self::Local(p) => p.display().to_string(),
            Self::Remote(h, p) => crate::address::service::format_address(h, p),
        }
    }
    pub fn name(&self) -> &str {
        match self {
            Self::Local(p) => p.file_name().and_then(|n| n.to_str()).unwrap_or(""),
            Self::Remote(_, p) => p.rsplit('/').next().unwrap_or(""),
        }
    }
    pub fn parent(&self) -> Self {
        let path = self.location();
        Self::from_location(&path.parent().unwrap_or(path), self.host().unwrap_or(""))
    }
    pub fn child(&self, name: &str) -> Result<Self> {
        let path = self.location();
        path.validate_child(name)?;
        Ok(Self::from_location(
            &path.child(name),
            self.host().unwrap_or(""),
        ))
    }
    /// Follow a relative path of several names, one validated step at a time.
    pub fn descend(&self, relative: &str) -> Result<Self> {
        Ok(Self::from_location(
            &self.location().descend(relative)?,
            self.host().unwrap_or(""),
        ))
    }
    pub fn at_or_within(&self, folder: &Self) -> bool {
        self == folder || self.within(folder)
    }
    /// Whether this path is inside `folder`, at any depth.
    pub fn within(&self, folder: &Self) -> bool {
        match (self, folder) {
            (Self::Local(path), Self::Local(folder)) => path != folder && path.starts_with(folder),
            (Self::Remote(host, path), Self::Remote(other, folder)) => {
                host == other
                    && path
                        .strip_prefix(folder.trim_end_matches('/'))
                        .is_some_and(|rest| rest.starts_with('/') && rest.len() > 1)
            }
            _ => false,
        }
    }
    pub(super) fn remote<'a>(&self, pool: &'a Pool) -> Result<&'a Remote> {
        let host = self.host().context("Expected remote path")?;
        pool.get(host)
            .map(Arc::as_ref)
            .with_context(|| format!("Connect to {host} to continue"))
    }
    pub fn fs<'a>(&self, pool: &'a Pool) -> Result<&'a SftpSession> {
        self.remote(pool)?.sftp()
    }
    pub fn storage<'a>(&self, pool: &'a Pool) -> Option<&'a crate::remote::storage::Storage> {
        pool.get(self.host()?)?.storage()
    }
    pub async fn list(&self, pool: &Pool) -> Result<Vec<Entry>> {
        match self {
            Self::Local(p) => {
                let path = p.clone();
                tokio::task::spawn_blocking(move || files::read_local(&path, true)).await?
            }
            Self::Remote(h, p) => files::read_remote(pool.get(h).context("Disconnected")?, p).await,
        }
    }
    pub async fn stamp(&self, pool: &Pool) -> Result<Option<Stamp>> {
        match self {
            Self::Remote(_, path) => self.remote(pool)?.stat(path).await,
            Self::Local(path) => match tokio::fs::symlink_metadata(path).await {
                Ok(meta) => Ok(Some(Stamp::from_local(&meta))),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e.into()),
            },
        }
    }
    pub async fn create_dir(&self, pool: &Pool) -> Result<()> {
        match self {
            Self::Local(path) => Ok(tokio::fs::create_dir(path).await?),
            Self::Remote(_, path) => self.remote(pool)?.mkdir(path).await,
        }
    }
    pub async fn remove_file(&self, pool: &Pool) -> Result<()> {
        match self {
            Self::Local(path) => Ok(tokio::fs::remove_file(path).await?),
            Self::Remote(_, path) => self.remote(pool)?.remove(path, false).await,
        }
    }
    pub async fn file(&self, pool: &Pool) -> Result<Stamp> {
        let stamp = self.stamp(pool).await?.context("File no longer exists")?;
        if stamp.kind != Kind::File {
            bail!("Expected a regular file. Check {}", self.label())
        }
        Ok(stamp)
    }
}

pub fn permission_mode(raw: &str) -> Result<u32> {
    let raw = raw.trim();
    anyhow::ensure!(
        raw.len() == 3 && raw.bytes().all(|n| matches!(n, b'0'..=b'7')),
        "Enter three octal digits, such as 640."
    );
    Ok(u32::from_str_radix(raw, 8)?)
}

impl Node {
    pub async fn check_permissions(&self, pool: &Pool) -> Result<()> {
        let stamp = self.stamp(pool).await?.context("File no longer exists")?;
        anyhow::ensure!(
            matches!(stamp.kind, Kind::File | Kind::Folder),
            "Cannot change permissions on a link or special file."
        );
        anyhow::ensure!(
            match self {
                Self::Local(_) => cfg!(unix),
                Self::Remote(..) => self.storage(pool).is_none(),
            },
            "Permissions are available on SFTP and Unix files."
        );
        Ok(())
    }

    pub async fn chmod(&self, pool: &Pool, mode: u32) -> Result<()> {
        anyhow::ensure!(mode <= 0o777, "Invalid permissions");
        self.check_permissions(pool).await?;
        match self {
            #[cfg(unix)]
            Self::Local(p) => {
                let p = p.clone();
                tokio::task::spawn_blocking(move || {
                    use nix::{
                        fcntl::AT_FDCWD,
                        sys::stat::{FchmodatFlags, Mode, fchmodat},
                    };
                    // This must also work when restoring permissions from 000.
                    fchmodat(
                        AT_FDCWD,
                        p.as_path(),
                        Mode::from_bits_truncate(mode as _),
                        FchmodatFlags::NoFollowSymlink,
                    )
                })
                .await??;
            }
            #[cfg(not(unix))]
            Self::Local(_) => bail!("This system does not support Unix permissions."),
            Self::Remote(_, path) => {
                self.fs(pool)?
                    .set_metadata(
                        path.as_str(),
                        russh_sftp::protocol::FileAttributes {
                            permissions: Some(mode),
                            ..Default::default()
                        },
                    )
                    .await?;
            }
        }
        Ok(())
    }
}
