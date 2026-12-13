//! Use the primary SFTP session to move the first bytes while extra
//! sessions start. No application data is sent until the normal path checks.
use super::{Node, Pool, Progress, Reader, THRESHOLD};
use crate::{
    files::Kind,
    remote::channels::{Channels, Handles, Ready},
};
use anyhow::Result;
use russh_sftp::client::{fs::File, rawsession::SftpResult};
use std::{io::Cursor, sync::Arc, time::Duration};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct Plan<'a> {
    channels: &'a Channels,
    latency: Duration,
}

impl<'a> Plan<'a> {
    fn new(node: &Node, pool: &'a Pool, size: u64, write: bool) -> Option<Self> {
        if size < THRESHOLD {
            return None;
        }
        let session = pool.get(node.host()?)?;
        let latency = session.latency();
        // Opening and closing extra handles costs several round trips.
        if latency.as_millis() < 10
            || (write && latency.as_millis() < 50 && size < 128 * 1024 * 1024)
        {
            return None;
        }
        Some(Self {
            channels: session.channels.as_ref()?,
            latency,
        })
    }

    async fn prepare(&self, progress: &Progress) -> Option<Ready<'a>> {
        let failed = progress.channel_failure.get_or_init(Arc::default);
        self.channels.prepare(self.latency, failed.clone()).await
    }
}

impl Node {
    // Negotiate capabilities while looking up the destination. No file
    // handles are opened until the usual conflict and ownership checks pass.
    pub(in crate::transfer) async fn preflight(&self, pool: &Pool, progress: &Progress) {
        if let Some(plan) = self.upload_plan(pool, progress)
            && plan.channels.cold()
        {
            plan.channels.negotiate(plan.latency).await;
        }
    }

    fn upload_plan<'a>(&self, pool: &'a Pool, progress: &Progress) -> Option<Plan<'a>> {
        let source = progress.source.get()?;
        if source.kind != Kind::File || progress.bandwidth.get().is_some() {
            return None;
        }
        Plan::new(self, pool, source.size, true)
    }

    pub(in crate::transfer) async fn open_reader(
        &self,
        pool: &Pool,
        progress: &Progress,
        size: u64,
    ) -> Result<Reader> {
        if matches!(self, Self::Local(_))
            && size >= 1024 * 1024
            && progress.bandwidth.get().is_none()
        {
            // Batch local reads across network packets to avoid scheduling
            // a new blocking filesystem operation for every SFTP request.
            return Ok(Box::new(tokio::io::BufReader::with_capacity(
                512 * 1024,
                self.reader(pool).await?,
            )));
        }
        if progress.bandwidth.get().is_some() {
            return self.reader(pool).await;
        }
        let (Self::Remote(_, path), Some(plan)) = (self, Plan::new(self, pool, size, false)) else {
            return self.reader(pool).await;
        };
        let open = async { plan.prepare(progress).await?.open(path, false).await };
        if !plan.channels.cold() {
            return match open.await {
                Some(files) => Ok(super::reader(files, 0, size)),
                None => self.reader(pool).await,
            };
        }
        // Exactly one initial read avoids speculative read-ahead on the
        // primary channel. Start the remaining ranges at its actual length.
        let first = async {
            let mut primary = self.reader(pool).await?;
            let mut bytes = vec![0; 256 * 1024];
            let n = primary.read(&mut bytes).await?;
            bytes.truncate(n);
            Ok::<_, anyhow::Error>((primary, bytes))
        };
        let (files, first) = tokio::join!(open, first);
        let (primary, bytes) = first?;
        let tail = match files {
            Some(files) => super::reader(files, bytes.len() as u64, size),
            None => primary,
        };
        Ok(Box::new(Cursor::new(bytes).chain(tail)))
    }

    pub(in crate::transfer) async fn start_upload(
        &self,
        pool: &Pool,
        progress: &Progress,
        open: impl Future<Output = SftpResult<File>>,
        input: &mut Reader,
        owned: &mut bool,
        fresh: bool,
    ) -> Result<(File, Option<Handles>, u64)> {
        let plan = self.upload_plan(pool, progress);
        let warm = fresh && plan.as_ref().is_some_and(|p| p.channels.cold());
        let prepare = async { plan.as_ref()?.prepare(progress).await };
        let create = async {
            let mut out = open.await?;
            *owned = true;
            let mut sent = 0;
            if warm {
                // Keep the writes queued on the primary session. If the
                // server declines more channels we can keep streaming.
                const PREFIX: u64 = 512 * 1024;
                match progress
                    .stream_unflushed(input.take(PREFIX), &mut out, PREFIX)
                    .await
                {
                    Ok(n) => sent = n,
                    Err(error) => {
                        let _ = out.close().await;
                        return Err(error);
                    }
                }
            }
            Ok((out, sent))
        };
        let (ready, opened) = tokio::join!(prepare, create);
        let (mut out, sent) = opened?;
        let (Some(ready), Self::Remote(_, path)) = (ready, self) else {
            return Ok((out, None, sent));
        };
        // Confirm the prefix while opening the other handles. No writes
        // at later offsets may start until the prefix is acknowledged.
        let confirm = async {
            if sent > 0 {
                out.flush().await?;
            }
            Ok::<_, std::io::Error>(())
        };
        let (confirmed, handles) = tokio::join!(confirm, ready.open(path, true));
        if let Err(error) = confirmed {
            if let Some(handles) = handles {
                let _ = handles.close().await;
            }
            let _ = out.close().await;
            return Err(error.into());
        }
        Ok((out, handles, sent))
    }
}
