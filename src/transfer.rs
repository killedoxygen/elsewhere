use crate::files::{Entry, Kind, read_local, read_remote, remote_join, validate_name};
use crate::remote::Remote;
use anyhow::{Context, Result, bail, ensure};
use russh_sftp::protocol::OpenFlags;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use tokio::fs::File;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Direction {
    Upload,
    Download,
}

#[derive(Default)]
pub struct Progress {
    pub bytes: AtomicU64,
    pub cancel: AtomicBool,
    // The worker gets the actual type and size even for OS drag-and-drop.
    // Only the top-level item determines the job icon and progress units.
    pub source: std::sync::OnceLock<(Kind, u64)>,
}

impl Progress {
    fn record_source(&self, directory: bool, bytes: u64) {
        let kind = if directory { Kind::Folder } else { Kind::File };
        let _ = self.source.set((kind, bytes));
    }

    fn check(&self) -> Result<()> {
        ensure!(!self.cancel.load(Relaxed), "Canceled");
        Ok(())
    }

    async fn stream(
        &self,
        mut source: impl AsyncRead + Unpin,
        mut dest: impl AsyncWrite + Unpin,
    ) -> Result<()> {
        let mut buf = vec![0; 128 * 1024];
        loop {
            self.check()?;
            let n = source.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            dest.write_all(&buf[..n]).await?;
            self.bytes.fetch_add(n as u64, Relaxed);
        }
        dest.flush().await?;
        self.check()
    }
}

#[derive(Clone)]
pub struct Transfer {
    pub dir: Direction,
    pub local: PathBuf,
    pub remote: String,
    pub name: String,
    pub kind: Kind,
}

impl Transfer {
    pub async fn run(&self, conn: &Remote, progress: &Progress) -> Result<()> {
        let mut todo = vec![(self.local.clone(), self.remote.clone(), self.name.clone())];
        // Iterative traversal keeps memory bounded by pending paths, never by file size.
        while let Some((local_dir, remote_dir, name)) = todo.pop() {
            progress.check()?;
            validate_name(&name)?;
            let local = local_dir.join(&name);
            let remote = remote_join(&remote_dir, &name);
            let children = match self.dir {
                Direction::Upload => {
                    let meta = tokio::fs::symlink_metadata(&local).await?;
                    progress.record_source(meta.is_dir(), meta.len());
                    if meta.is_file() {
                        upload(conn, &local, &remote_dir, &remote, progress).await?;
                        continue;
                    }
                    ensure!(meta.is_dir(), "Skipping link or special file {name}");
                    let path = local.clone();
                    let children =
                        tokio::task::spawn_blocking(move || read_local(&path, true)).await??;
                    conn.sftp
                        .create_dir(remote.clone())
                        .await
                        .context("Cannot create remote directory. Check for an existing name")?;
                    children
                }
                Direction::Download => {
                    let meta = conn.sftp.symlink_metadata(remote.as_str()).await?;
                    progress.record_source(meta.is_dir(), meta.len());
                    if meta.file_type().is_file() {
                        download(conn, &remote, &local, progress).await?;
                        continue;
                    }
                    ensure!(meta.is_dir(), "Skipping link or special file {name}");
                    let children = read_remote(conn, &remote).await?;
                    tokio::fs::create_dir(&local).await?;
                    children
                }
            };
            for Entry { name, kind, .. } in children {
                if !matches!(kind, Kind::File | Kind::Folder) {
                    bail!("Cannot transfer link or special file {name}")
                }
                todo.push((local.clone(), remote.clone(), name));
            }
        }
        Ok(())
    }
}

async fn upload(
    conn: &Remote,
    source: &Path,
    folder: &str,
    dest: &str,
    progress: &Progress,
) -> Result<()> {
    let fs = &conn.sftp;
    ensure!(
        !fs.try_exists(dest).await?,
        "The destination already exists"
    );
    let source = File::open(source).await?;
    let temp = remote_join(
        folder,
        &format!(".elsewhere-{:016x}.part", fastrand::u64(..)),
    );
    let mut file = fs
        .open_with_flags(
            temp.as_str(),
            OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE,
        )
        .await?;
    let transfer = progress.stream(source, &mut file).await;
    let close = file.close().await;
    let result = async {
        transfer?;
        close?;
        progress.check()?;
        // Use SFTP v3 RENAME. The POSIX extension would replace existing files.
        fs.rename(temp.as_str(), dest).await?;
        Ok(())
    }
    .await;
    if result.is_err() {
        let _ = fs.remove_file(temp).await;
    }
    result
}

async fn download(conn: &Remote, source: &str, dest: &Path, progress: &Progress) -> Result<()> {
    ensure!(
        !tokio::fs::try_exists(dest).await?,
        "The destination already exists"
    );
    let source = conn.sftp.open(source).await?;
    let folder = dest.parent().context("No destination folder")?.to_owned();
    let (file, temp) = tokio::task::spawn_blocking(move || {
        tempfile::Builder::new()
            .prefix(".elsewhere-")
            .tempfile_in(folder)
    })
    .await??
    .into_parts();
    progress.stream(source, File::from_std(file)).await?;
    progress.check()?;
    temp.persist_noclobber(dest)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::{Edit, Location, edit};
    use tokio::process::Command;

    #[tokio::test]
    async fn cancellation_stops_before_writing() {
        let p = Progress::default();
        p.cancel.store(true, Relaxed);
        let mut out = vec![];
        assert!(p.stream(&b"data"[..], &mut out).await.is_err());
        assert!(out.is_empty());
    }

    // Exercises a real OpenSSH subsystem over pipes without logging in to a host.
    #[tokio::test]
    #[ignore = "requires openssh-sftp-server"]
    async fn openssh_round_trip() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let server = std::env::var_os("SFTP_SERVER")
            .unwrap_or_else(|| "/usr/lib/openssh/sftp-server".into());
        let mut command = Command::new(server);
        command.current_dir(root);
        let (remote, _exited) = Remote::start(command).await?;
        let (home, _) = Location::Remote(".".into()).list(Some(&remote)).await?;
        edit(&home, Some(&remote), Edit::NewFolder("incoming".into())).await?;
        let local = root.join("source");
        std::fs::create_dir_all(local.join("My files/empty"))?;
        let payload = vec![123u8; 3_123_456];
        std::fs::write(local.join("My files/ü 'quotes'.bin"), &payload)?;
        std::fs::write(local.join("My files/.hidden"), [])?;
        let mut task = Transfer {
            dir: Direction::Upload,
            local,
            remote: home.child("incoming").label(),
            name: "My files".into(),
            kind: Kind::Folder,
        };
        let p = Progress::default();
        task.run(&remote, &p).await?;
        assert_eq!(p.source.get().unwrap().0, Kind::Folder);
        assert_eq!(p.bytes.load(Relaxed), payload.len() as u64);
        task.dir = Direction::Download;
        task.local = root.to_path_buf();
        task.run(&remote, &p).await?;
        assert_eq!(
            std::fs::read(root.join("My files/ü 'quotes'.bin"))?,
            payload
        );
        assert!(root.join("My files/empty").is_dir());
        assert!(root.join("My files/.hidden").exists());
        assert!(task.run(&remote, &p).await.is_err());
        let dest = home.child("incoming").child("My files");
        edit(
            &dest,
            Some(&remote),
            Edit::Rename(".hidden".into(), "new".into()),
        )
        .await?;
        task.name = "new".into();
        task.remote = dest.label();
        std::fs::write(root.join("new"), b"keep")?;
        assert!(task.run(&remote, &p).await.is_err());
        assert_eq!(std::fs::read(root.join("new"))?, b"keep");
        task.dir = Direction::Upload;
        assert!(task.run(&remote, &p).await.is_err());
        assert!(
            remote
                .sftp
                .read(dest.child("new").label())
                .await?
                .is_empty()
        );
        edit(&dest, Some(&remote), Edit::Delete("new".into(), Kind::File)).await?;
        Ok(())
    }
}
