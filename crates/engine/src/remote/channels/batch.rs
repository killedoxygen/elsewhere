//! Reuse existing authenticated capacity for small files.
//! Never open another TCP connection for a batch of small files.
use super::{Channels, File, Handles, Session};
use anyhow::Result;
use russh_sftp::{
    client::error::Error,
    protocol::{self, OpenFlags, StatusCode},
};
use std::sync::{Arc, atomic::Ordering::Relaxed};
use tokio::sync::{OwnedSemaphorePermit, SemaphorePermit};

pub struct Lane<'a> {
    pub(super) session: Arc<Session>,
    _permit: OwnedSemaphorePermit,
    _batch: SemaphorePermit<'a>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LaneKind {
    Shared,
    Read,
    Copy,
}

impl Channels {
    fn candidates(&self, usage: LaneKind) -> impl Iterator<Item = Arc<Session>> + '_ {
        // Only borrow established data connections for reads. Keep creates
        // and publication on the original authenticated connection.
        let idle = usage == LaneKind::Read && self.permit.available_permits() != 0;
        let workers = self
            .workers
            .get()
            .filter(|_| idle)
            .into_iter()
            .flatten()
            .filter_map(|w| w.borrow().clone());
        self.sessions
            .get()
            .into_iter()
            .flatten()
            .cloned()
            .chain(workers)
            .filter(move |s| !s.dead.load(Relaxed) && (usage != LaneKind::Copy || s.copy_data))
    }

    pub fn available_files(&self) -> usize {
        if self.disabled.load(Relaxed) {
            return 0;
        }
        let free = self
            .candidates(LaneKind::Read)
            .map(|s| s.files.available_permits())
            .sum::<usize>();
        free.min(self.batch.available_permits())
    }

    pub fn lane(&self) -> Option<Lane<'_>> {
        self.borrow_lane(LaneKind::Shared)
    }

    pub fn read_lane(&self) -> Option<Lane<'_>> {
        self.borrow_lane(LaneKind::Read)
    }

    pub fn copy_lane(&self) -> Option<Lane<'_>> {
        self.borrow_lane(LaneKind::Copy)
    }

    fn borrow_lane(&self, usage: LaneKind) -> Option<Lane<'_>> {
        if self.disabled.load(Relaxed) {
            return None;
        }
        let count = if usage == LaneKind::Copy { 2 } else { 1 };
        let batch = self.batch.try_acquire_many(count).ok()?;
        let session = self
            .candidates(usage)
            .max_by_key(|s| s.files.available_permits())?;
        let permit = session.files.clone().try_acquire_many_owned(count).ok()?;
        Some(Lane {
            session,
            _permit: permit,
            _batch: batch,
        })
    }
}

impl Lane<'_> {
    pub fn failed(&self, error: &anyhow::Error) -> bool {
        if error.downcast_ref().is_some_and(Handles::transport_error) {
            self.session.dead.store(true, Relaxed);
            let _ = self.session.raw.close_session();
            return true;
        }
        false
    }

    // One OPEN and two READDIR requests cover most directories. Increase
    // the batch only when both replies contained names. Drain the whole
    // batch before closing so a late reply can never lose an entry.
    pub async fn list(&self, path: &str) -> Result<Vec<protocol::File>> {
        let raw = &self.session.raw;
        let dir = File::wrap(&self.session, raw.opendir(path).await?.handle);
        let mut files = Vec::new();
        let mut count = 2;
        loop {
            let requests = (0..count).map(|_| raw.readdir(dir.request().1));
            let mut end = false;
            for reply in futures_util::future::join_all(requests).await {
                match reply {
                    Ok(page) if !page.files.is_empty() => files.extend(page.files),
                    Ok(_) => anyhow::bail!("Server returned an empty directory page"),
                    Err(Error::Status(s)) if s.status_code == StatusCode::Eof => end = true,
                    Err(error) => return Err(error.into()),
                }
            }
            if end {
                // All pages have arrived. As with file reads, return the
                // data while the read-only handle closes in the background.
                drop(dir);
                return Ok(files);
            }
            count = (count * 4).min(32);
        }
    }

    // A failed reader has no side effects. Retire that subsystem and let
    // the caller repeat the read on the primary channel.
    pub async fn try_read(&self, path: &str, length: usize) -> Result<Option<Vec<u8>>> {
        match self.read(path, length).await {
            Ok(data) => Ok(Some(data)),
            Err(error) if self.failed(&error) => Ok(None),
            Err(error) => Err(error),
        }
    }

    async fn read(&self, path: &str, length: usize) -> Result<Vec<u8>> {
        let file = File::open_file(&self.session, path, OpenFlags::READ).await?;
        let data = file.read_range(0, length).await?;
        // Closing the read handle can overlap saving the local copy.
        drop(file);
        Ok(data)
    }

    /// READ and the following LSTAT must use the same subsystem. A short
    /// read needs more packets, so let the ordinary reader recheck it.
    pub async fn read_checked(
        &self,
        path: &str,
        length: usize,
    ) -> Result<Option<(Vec<u8>, protocol::FileAttributes)>> {
        let read = async {
            let file = File::open_file(&self.session, path, OpenFlags::READ).await?;
            let (raw, handle) = file.request();
            let (data, after) =
                tokio::join!(biased; raw.read(handle, 0, length as u32), raw.lstat(path));
            let (data, attrs) = (data?.data, after?.attrs);
            if data.len() > length {
                return Err(Error::UnexpectedPacket.into());
            }
            Ok((data.len() == length).then_some((data, attrs)))
        };
        match read.await {
            Err(error) if self.failed(&error) => Ok(None),
            result => result,
        }
    }

    pub async fn write(
        &self,
        path: &str,
        data: &[u8],
        owned: &mut bool,
    ) -> Result<protocol::FileAttributes> {
        let file = self.create(path, owned).await?;
        let (raw, handle) = file.request();
        // Queue the post-close length check behind the write, sync and
        // close. A failed operation must never cancel an outstanding CLOSE.
        let write = raw.write_nowait(handle.as_bytes(), 0, data);
        let (sent, finished, saved) = tokio::join!(biased;
            async { write?.await }, file.finish(), self.session.raw.lstat(path)
        );
        sent?;
        finished?;
        Ok(saved?.attrs)
    }

    pub(super) async fn create(&self, path: &str, owned: &mut bool) -> Result<Arc<File>> {
        let file = File::open_file(
            &self.session,
            path,
            OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE,
        )
        .await?;
        *owned = true;
        Ok(file)
    }
}
