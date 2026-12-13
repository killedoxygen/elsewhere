use super::{Node, Pool, Progress, RestartRequired};
use crate::files::Entry;
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::sync::atomic::Ordering::Relaxed;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub type Reader = Box<dyn AsyncRead + Unpin + Send>;
pub type Fingerprint = [u8; 32];

// Open, read and check EOF in one blocking operation. Never allocate
// from a changing file length or read an unbounded virtual file.
pub(super) async fn local_block(path: &std::path::Path, size: u64) -> Result<Vec<u8>> {
    use std::io::Read;
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || {
        let mut file = std::fs::File::open(path)?;
        let mut data = vec![0; size as usize];
        file.read_exact(&mut data)?;
        ensure!(file.read(&mut [0])? == 0, "Source grew during transfer");
        Ok(data)
    })
    .await?
}

impl Node {
    pub(super) async fn open_copy(
        &self,
        pool: &Pool,
        progress: &Progress,
        size: u64,
        lane: Option<&crate::remote::channels::Lane<'_>>,
    ) -> Result<Reader> {
        if let (Some(lane), Node::Remote(_, path)) = (lane, self)
            && size <= crate::remote::channels::BLOCK as u64
            && let Some(data) = lane.try_read(path, size as usize).await?
        {
            return Ok(Box::new(std::io::Cursor::new(data)));
        }
        if let Node::Local(path) = self
            && (1..=crate::remote::channels::BLOCK as u64).contains(&size)
            && progress.bandwidth.get().is_none()
        {
            return Ok(Box::new(std::io::Cursor::new(
                local_block(path, size).await?,
            )));
        }
        self.data_reader(pool, progress, size).await
    }

    pub(super) async fn data_reader(
        &self,
        pool: &Pool,
        progress: &Progress,
        size: u64,
    ) -> Result<Reader> {
        let reader = self.open_reader(pool, progress, size).await?;
        // SFTP would start a speculative window of reads just to find EOF.
        // We check both file stamps after copying or verifying the known range.
        // Other protocols may require an actual EOF for the final status.
        // A virtual file can report zero length and still return data.
        if size > 0 && self.host().is_some() && self.storage(pool).is_none() {
            return Ok(Box::new(reader.take(size)));
        }
        Ok(reader)
    }

    pub async fn reader(&self, pool: &Pool) -> Result<Reader> {
        Ok(match self {
            Self::Local(path) => Box::new(tokio::fs::File::open(path).await?),
            Self::Remote(_, path) => {
                if let Some(s) = self.storage(pool) {
                    s.reader(path).await?
                } else {
                    Box::new(self.fs(pool)?.open(path.as_str()).await?)
                }
            }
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

    /// For short remote files another read at EOF would open a full read-ahead
    /// window. Check the listing against a fresh stat instead of guessing at EOF.
    pub async fn compare_digest(&self, pool: &Pool, listed: &Entry) -> Result<Fingerprint> {
        if listed.size > 128 * 1024 {
            return self.digest(pool).await;
        }
        if let Self::Local(path) = self {
            let path = path.clone();
            let size = listed.size;
            return tokio::task::spawn_blocking(move || {
                let file = std::fs::File::open(path)?;
                let mut hash = Sha256::new();
                let n = std::io::copy(&mut std::io::Read::take(file, size + 1), &mut hash)?;
                ensure!(
                    n == size,
                    "A local file changed during comparison. Compare again."
                );
                Ok(hash.finalize().into())
            })
            .await?;
        }
        let lane = self
            .host()
            .and_then(|host| pool.get(host))
            .and_then(|remote| remote.channels.as_ref())
            .and_then(|c| c.read_lane());
        let (bytes, after) = if let (Self::Remote(_, path), Some(lane)) = (self, lane)
            && listed.size > 0
            && let Some((bytes, attrs)) = lane.read_checked(path, listed.size as usize).await?
        {
            (bytes, super::Stamp::from_sftp(attrs))
        } else {
            let mut reader = self.reader(pool).await?;
            let mut bytes = vec![0; listed.size as usize];
            reader.read_exact(&mut bytes).await?;
            if self.storage(pool).is_some() {
                ensure!(
                    reader.read(&mut [0u8; 1]).await? == 0,
                    "A remote file grew during comparison."
                );
            }
            (bytes, self.file(pool).await?)
        };
        ensure!(
            after.kind == crate::files::Kind::File
                && after.size == listed.size
                && after.modified == listed.modified,
            "{} changed during comparison. Compare again.",
            self.name()
        );
        Ok(Sha256::digest(bytes).into())
    }

    // Consume and validate the existing prefix before appending. A filename
    // and length alone cannot establish that the partial file belongs here.
    pub async fn resume_offset(
        &self,
        pool: &Pool,
        input: &mut Reader,
        progress: &Progress,
        confirmed: Option<u64>,
    ) -> Result<Option<u64>> {
        let Some(meta) = self.stamp(pool).await? else {
            return Ok(None);
        };
        ensure!(
            meta.kind == crate::files::Kind::File,
            "Invalid partial file"
        );
        let standalone = progress
            .source
            .get()
            .filter(|s| s.kind == crate::files::Kind::File);
        if let Some(source) = standalone {
            ensure!(
                meta.size <= source.size,
                RestartRequired("The partial is larger than the source. Choose Start over.")
            );
        }
        let prefix = confirmed.unwrap_or(meta.size).min(meta.size);
        if prefix == 0 {
            return Ok(Some(0));
        }
        let mut partial = self.data_reader(pool, progress, prefix).await?;
        ensure!(
            progress
                .matches_bytes(input, &mut partial, prefix, None)
                .await?,
            RestartRequired(
                "The saved data doesn’t match the source. Choose Start over to copy a fresh version."
            )
        );
        progress.reused.fetch_add(prefix, Relaxed);
        progress.bytes.fetch_add(prefix, Relaxed);
        Ok(Some(prefix))
    }
}
impl Progress {
    pub async fn stream(
        &self,
        source: impl AsyncRead + Unpin,
        dest: impl AsyncWrite + Unpin,
    ) -> Result<u64> {
        let size = self
            .source
            .get()
            .filter(|s| s.kind == crate::files::Kind::File)
            .map_or(u64::MAX, |s| s.size);
        self.stream_sized(source, dest, size).await
    }

    pub(super) async fn stream_sized(
        &self,
        source: impl AsyncRead + Unpin,
        mut dest: impl AsyncWrite + Unpin,
        size: u64,
    ) -> Result<u64> {
        let count = self.stream_unflushed(source, &mut dest, size).await?;
        dest.flush().await?;
        self.check()?;
        Ok(count)
    }

    pub(super) async fn stream_unflushed(
        &self,
        mut source: impl AsyncRead + Unpin,
        mut dest: impl AsyncWrite + Unpin,
        size: u64,
    ) -> Result<u64> {
        // Folder jobs share a meter. Size each buffer for the individual file.
        let capacity = size.clamp(4096, 128 * 1024) as usize;
        let mut buf = vec![0; self.buffer_size(capacity)];
        let mut count = 0;
        loop {
            self.check()?;
            let n = source.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            self.before_write(n as u64).await?;
            dest.write_all(&buf[..n]).await?;
            count += n as u64;
            self.bytes.fetch_add(n as u64, Relaxed);
        }
        self.check()?;
        Ok(count)
    }
}
