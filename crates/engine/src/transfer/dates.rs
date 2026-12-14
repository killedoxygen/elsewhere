//! Set times on the staged file. Failure leaves an existing destination intact.
use super::{Node, Pool};
use anyhow::{Context, Result};
use std::time::SystemTime;

impl Node {
    pub(super) async fn preserve_date(&self, pool: &Pool, modified: SystemTime) -> Result<()> {
        match self {
            Self::Local(path) => {
                let path = path.clone();
                tokio::task::spawn_blocking(move || set_local(&path, modified)).await??;
            }
            Self::Remote(_, path) if self.storage(pool).is_none() => {
                let session = self.fs(pool)?;
                let attrs = session.symlink_metadata(path.as_str()).await?;
                anyhow::ensure!(attrs.is_regular(), "The staged file was replaced.");
                let seconds =
                    u32::try_from(modified.duration_since(SystemTime::UNIX_EPOCH)?.as_secs())
                        .context("The date is outside the SFTP date range.")?;
                session
                    .set_metadata(
                        path.as_str(),
                        russh_sftp::protocol::FileAttributes {
                            mtime: Some(seconds),
                            atime: attrs.atime.or(Some(seconds)),
                            ..Default::default()
                        },
                    )
                    .await?;
            }
            // Object stores and HTTP/FTP adapters assign their own write times.
            Self::Remote(..) => (),
        }
        Ok(())
    }
}

#[cfg(unix)]
fn set_local(path: &std::path::Path, modified: SystemTime) -> Result<()> {
    use nix::{
        fcntl::AT_FDCWD,
        sys::{
            stat::{UtimensatFlags, utimensat},
            time::TimeSpec,
        },
    };
    let date = chrono::DateTime::<chrono::Utc>::from(modified);
    let time = TimeSpec::new(date.timestamp() as _, date.timestamp_subsec_nanos().into());
    utimensat(
        AT_FDCWD,
        path,
        &TimeSpec::UTIME_OMIT,
        &time,
        UtimensatFlags::NoFollowSymlink,
    )?;
    Ok(())
}

#[cfg(not(unix))]
fn set_local(path: &std::path::Path, modified: SystemTime) -> Result<()> {
    let mut options = std::fs::OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_OPEN_REPARSE_POINT
        options.custom_flags(0x00200000);
    }
    options.write(true).open(path)?.set_modified(modified)?;
    Ok(())
}
