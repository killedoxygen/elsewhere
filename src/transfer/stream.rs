use super::{Node, Pool, Progress};
use anyhow::{Result, ensure};
use russh_sftp::protocol::{FileAttributes, OpenFlags};
use sha2::{Digest, Sha256};
use std::sync::atomic::Ordering::Relaxed;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncSeekExt, AsyncWrite, AsyncWriteExt, SeekFrom};

pub type Reader = Box<dyn AsyncRead + Unpin + Send>;
pub type Fingerprint = [u8; 32];

impl Node {
    pub async fn reader(&self, pool: &Pool) -> Result<Reader> {
        Ok(match self {
            Self::Local(path) => Box::new(tokio::fs::File::open(path).await?),
            Self::Remote(_, path) => Box::new(self.fs(pool)?.open(path.as_str()).await?),
        })
    }

    pub async fn digest(&self, pool: &Pool) -> Result<Fingerprint> {
        let mut reader = self.reader(pool).await?;
        let mut buf = vec![0; 128 * 1024];
        let mut hash = Sha256::new();
        loop {
            let n = reader.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
        Ok(hash.finalize().into())
    }

    // Consume and validate the existing prefix before appending. A filename
    // and length alone cannot establish that the partial file belongs here.
    pub async fn resume_offset(
        &self,
        pool: &Pool,
        input: &mut Reader,
        progress: &Progress,
    ) -> Result<Option<u64>> {
        let Some(meta) = self.stamp(pool).await? else {
            return Ok(None);
        };
        ensure!(
            meta.kind == crate::files::Kind::File,
            "Invalid partial file"
        );
        let mut partial = self.reader(pool).await?;
        let mut left = meta.size;
        let mut a = vec![0; 128 * 1024];
        let mut b = vec![0; 128 * 1024];
        while left != 0 {
            progress.check()?;
            let n = left.min(a.len() as u64) as usize;
            tokio::try_join!(
                input.read_exact(&mut a[..n]),
                partial.read_exact(&mut b[..n])
            )?;
            ensure!(
                a[..n] == b[..n],
                "Source changed. Restart the transfer to copy the new version."
            );
            left -= n as u64;
        }
        progress.reused.fetch_add(meta.size, Relaxed);
        progress.bytes.fetch_add(meta.size, Relaxed);
        Ok(Some(meta.size))
    }

    pub async fn fill(
        &self,
        pool: &Pool,
        input: &mut Reader,
        offset: Option<u64>,
        progress: &Progress,
        mode: Option<u32>,
        owned: &mut bool,
    ) -> Result<u64> {
        let pos = offset.unwrap_or_default();
        match self {
            Self::Local(path) => {
                let mut options = tokio::fs::OpenOptions::new();
                options.write(true).create_new(offset.is_none());
                #[cfg(unix)]
                options.mode(0o600);
                let mut out = options.open(path).await?;
                *owned = true;
                if pos > 0 {
                    out.seek(SeekFrom::Start(pos)).await?;
                }
                let result = progress.stream(input, &mut out).await;
                out.flush().await?;
                let n = result?;
                #[cfg(unix)]
                if let Some(mode) = mode {
                    out.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(mode))
                        .await?;
                }
                Ok(pos + n)
            }
            Self::Remote(_, path) => {
                let mut flags = OpenFlags::WRITE;
                if offset.is_none() {
                    flags |= OpenFlags::CREATE | OpenFlags::EXCLUDE;
                }
                let attr = FileAttributes {
                    permissions: mode,
                    ..Default::default()
                };
                let mut out = self
                    .fs(pool)?
                    .open_with_flags_and_attributes(path.as_str(), flags, attr)
                    .await?;
                *owned = true;
                if pos > 0 {
                    out.seek(SeekFrom::Start(pos)).await?;
                }
                let result = progress.stream(input, &mut out).await;
                let close = out.close().await;
                let n = result?;
                close?;
                if let Some(mode) = mode {
                    self.fs(pool)?
                        .set_metadata(
                            path.as_str(),
                            FileAttributes {
                                permissions: Some(mode),
                                ..Default::default()
                            },
                        )
                        .await?;
                }
                Ok(pos + n)
            }
        }
    }
}
impl Progress {
    pub async fn stream(
        &self,
        mut source: impl AsyncRead + Unpin,
        mut dest: impl AsyncWrite + Unpin,
    ) -> Result<u64> {
        let mut buf = vec![0; 128 * 1024];
        let mut count = 0;
        loop {
            self.check()?;
            let n = source.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            dest.write_all(&buf[..n]).await?;
            count += n as u64;
            self.bytes.fetch_add(n as u64, Relaxed);
        }
        dest.flush().await?;
        self.check()?;
        Ok(count)
    }
}
