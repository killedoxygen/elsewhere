//! Write to an exclusively created partial, or append after validating its prefix.
use super::{Node, Pool, Progress, Reader};
use anyhow::Result;
use russh_sftp::protocol::{FileAttributes, OpenFlags};
use tokio::io::{AsyncSeekExt, AsyncWriteExt, SeekFrom};

pub(super) struct Staging {
    // None requires exclusive creation. Some(0) reuses an empty partial.
    pub offset: Option<u64>,
    pub mode: Option<u32>,
    pub size: u64,
}

impl Node {
    pub(super) async fn fill(
        &self,
        pool: &Pool,
        input: &mut Reader,
        staging: Staging,
        progress: &Progress,
        owned: &mut bool,
    ) -> Result<u64> {
        let Staging { offset, mode, size } = staging;
        let pos = offset.unwrap_or_default();
        let remaining = size.saturating_sub(pos);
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
                let result = progress.stream_unflushed(input, &mut out, remaining).await;
                out.flush().await?;
                let n = result?;
                #[cfg(unix)]
                if let Some(mode) = mode {
                    out.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(mode))
                        .await?;
                }
                // A flush only drains Tokio's buffers. Delayed allocation may
                // still fail on disk and must fail before replacing anything.
                out.sync_all().await?;
                Ok(pos + n)
            }
            Self::Remote(_, path) => {
                if let Some(provider) = self.storage(pool) {
                    return provider
                        .fill(path, input, offset, size, progress, owned)
                        .await;
                }
                let mut flags = OpenFlags::WRITE;
                if offset.is_none() {
                    flags |= OpenFlags::CREATE | OpenFlags::EXCLUDE;
                }
                let attr = FileAttributes {
                    permissions: mode,
                    ..Default::default()
                };
                let open =
                    self.fs(pool)?
                        .open_with_flags_and_attributes(path.as_str(), flags, attr);
                let (mut out, handles, sent) = self
                    .start_upload(pool, progress, open, input, owned, offset.is_none())
                    .await?;
                if pos > 0 {
                    out.seek(SeekFrom::Start(pos)).await?;
                }
                let pos = pos + sent;
                let result = if let Some(files) = handles {
                    super::parallel::upload(files, input, &mut out, pos, progress).await
                } else {
                    progress
                        .stream_sized(input, &mut out, remaining.saturating_sub(sent))
                        .await
                };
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

impl super::Transfer {
    pub(super) async fn stage(
        &self,
        pool: &Pool,
        progress: &Progress,
        temp: &Node,
        mut staging: Staging,
        owned: &mut bool,
        lane: Option<&crate::remote::channels::Lane<'_>>,
    ) -> Result<(u64, Option<super::Stamp>)> {
        let size = staging.size;
        if let (Some(lane), Node::Remote(_, from), Node::Remote(_, dest)) = (lane, &self.from, temp)
        {
            lane.copy_to(from, dest, size, owned, |bytes| {
                progress
                    .bytes
                    .fetch_add(bytes, std::sync::atomic::Ordering::Relaxed);
                progress.check()
            })
            .await?;
            return Ok((size, None));
        }
        if let (Some(lane), Node::Local(local), Node::Remote(_, path)) = (lane, &self.from, temp) {
            let data = super::stream::local_block(local, size).await?;
            progress.before_write(size).await?;
            let saved = lane.write(path, &data, owned).await?;
            progress
                .bytes
                .fetch_add(size, std::sync::atomic::Ordering::Relaxed);
            return Ok((size, Some(super::Stamp::from_sftp(&saved))));
        }
        let mut reader = self.from.open_copy(pool, progress, size, lane).await?;
        if self.resume {
            staging.offset = temp
                .resume_offset(pool, &mut reader, progress, self.confirmed)
                .await?;
        }
        let bytes = temp
            .fill(pool, &mut reader, staging, progress, owned)
            .await?;
        Ok((bytes, None))
    }
}
