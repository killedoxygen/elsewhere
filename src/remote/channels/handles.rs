use super::{Session, Worker};
use anyhow::Result;
use futures_util::future::join_all;
use russh_sftp::{
    client::{RawSftpSession, error::Error},
    protocol::{OpenFlags, SftpHandle, StatusCode},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};
use tokio::sync::{OwnedSemaphorePermit, oneshot, watch};

pub struct Ready<'a> {
    pub(super) sessions: &'a [Arc<Session>],
    pub(super) expand: watch::Sender<usize>,
    pub(super) workers: &'a [Worker],
    pub(super) permit: OwnedSemaphorePermit,
    pub(super) latency: Duration,
    pub(super) disabled: Arc<AtomicBool>,
    pub(super) failed: Arc<AtomicBool>,
}

pub struct Handles {
    pub shared: Vec<Arc<File>>,
    pub latency: Duration,
    expand: watch::Sender<usize>,
    connecting: Vec<oneshot::Receiver<Arc<File>>>,
    pub independent: Vec<Arc<File>>,
    _permit: OwnedSemaphorePermit,
    disabled: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
}

pub struct File {
    session: Arc<Session>,
    handle: Option<SftpHandle>,
}

impl File {
    async fn open(session: Arc<Session>, path: &str, write: bool) -> Option<Arc<Self>> {
        if session.dead.load(Relaxed) {
            return None;
        }
        let flags = if write {
            OpenFlags::WRITE
        } else {
            OpenFlags::READ
        };
        Self::open_file(&session, path, flags).await.ok()
    }

    pub(super) fn wrap(session: &Arc<Session>, handle: SftpHandle) -> Arc<Self> {
        Arc::new(Self {
            session: session.clone(),
            handle: Some(handle),
        })
    }

    pub(super) async fn open_file(
        session: &Arc<Session>,
        path: &str,
        flags: OpenFlags,
    ) -> Result<Arc<Self>, Error> {
        let handle = session
            .raw
            .open(path, flags, Default::default())
            .await?
            .handle;
        Ok(Self::wrap(session, handle))
    }

    pub fn request(&self) -> (&RawSftpSession, &SftpHandle) {
        (&self.session.raw, self.handle.as_ref().unwrap())
    }

    pub fn retire(&self) {
        self.session.dead.store(true, Relaxed);
        let _ = self.session.raw.close_session();
    }

    pub async fn read_range(&self, offset: u64, length: usize) -> Result<Vec<u8>, Error> {
        let (session, handle) = self.request();
        let mut bytes = Vec::new();
        while bytes.len() < length {
            let left = length - bytes.len();
            let data = session
                .read(handle, offset + bytes.len() as u64, left as u32)
                .await?
                .data;
            if data.is_empty() || data.len() > left {
                return Err(Error::UnexpectedPacket);
            }
            if bytes.is_empty() {
                bytes = data;
            } else {
                bytes.extend_from_slice(&data);
            }
        }
        Ok(bytes)
    }

    pub(super) async fn finish(self: Arc<Self>) -> Result<()> {
        self.close_handle(true).await
    }

    pub(super) async fn close(self: Arc<Self>) -> Result<()> {
        self.close_handle(false).await
    }

    async fn close_handle(self: Arc<Self>, sync: bool) -> Result<()> {
        let mut file =
            Arc::try_unwrap(self).map_err(|_| anyhow::anyhow!("Writes still pending"))?;
        let raw = &file.session.raw;
        let handle = file.handle.take().unwrap();
        if sync && file.session.fsync {
            // SFTP v3 §6.1 orders operations on one file in a single
            // subsystem. Poll in wire order and collect both replies,
            // including CLOSE when FSYNC fails.
            let (synced, closed) = tokio::join!(biased; raw.fsync(&handle), raw.close(&handle));
            synced?;
            closed?;
        } else {
            raw.close(handle).await?;
        }
        Ok(())
    }
}

impl Drop for File {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let session = self.session.clone();
            runtime.spawn(async move {
                let _ = session.raw.close(handle).await;
            });
        }
    }
}

impl Ready<'_> {
    // Additional writers can only open an existing partial. They can never
    // create, truncate, rename or remove a file.
    pub async fn open(self, path: &str, write: bool) -> Option<Handles> {
        let mut connecting = Vec::with_capacity(self.workers.len());
        for mut worker in self.workers.iter().cloned() {
            let name = path.to_owned();
            let (mut send, receive) = oneshot::channel();
            connecting.push(receive);
            tokio::spawn(async move {
                let session = tokio::select! {
                    _ = send.closed() => return,
                    ready = worker.wait_for(Option::is_some) => ready.ok().and_then(|s| s.clone()),
                };
                // Once OPEN is on the wire, collect its handle even if the
                // transfer ends. Dropping an undelivered File closes it.
                if let Some(session) = session
                    && let Some(file) = File::open(session, &name, write).await
                {
                    let _ = send.send(file);
                }
            });
        }
        let shared: Vec<_> = join_all(
            self.sessions
                .iter()
                .cloned()
                .map(|s| File::open(s, path, write)),
        )
        .await
        .into_iter()
        .flatten()
        .collect();
        if shared.len() < 2 {
            self.disabled.store(true, Relaxed);
            return None;
        }
        Some(Handles {
            shared,
            expand: self.expand,
            connecting,
            independent: Vec::new(),
            latency: self.latency,
            _permit: self.permit,
            disabled: self.disabled,
            failed: self.failed,
        })
    }
}

impl Handles {
    pub fn expanded(&self) -> bool {
        *self.expand.borrow() > 0
    }

    pub fn expand(&self, count: usize) {
        if !self.connecting.is_empty() && *self.expand.borrow() < count {
            self.expand.send_replace(count);
        }
    }

    pub fn collect_ready(&mut self) -> usize {
        let before = self.independent.len();
        self.connecting.retain_mut(|receiver| {
            match receiver.try_recv() {
                Ok(file) => self.independent.push(file),
                Err(oneshot::error::TryRecvError::Empty) => return true,
                Err(oneshot::error::TryRecvError::Closed) => {}
            }
            false
        });
        self.independent.len() - before
    }

    pub fn transport_error(error: &Error) -> bool {
        match error {
            Error::Status(s) => matches!(
                s.status_code,
                StatusCode::ConnectionLost | StatusCode::NoConnection
            ),
            Error::IO(_) | Error::Timeout | Error::UnexpectedBehavior(_) => true,
            _ => false,
        }
    }

    pub fn interrupted(&self) {
        self.disabled.store(true, Relaxed);
        self.failed.store(true, Relaxed);
    }

    pub async fn close(mut self) -> Result<()> {
        self.connecting.clear();
        let files = self.shared.drain(..).chain(self.independent.drain(..));
        for result in join_all(files.map(File::close)).await {
            if let Err(e) = result {
                if e.downcast_ref().is_some_and(Self::transport_error) {
                    self.interrupted();
                }
                return Err(e);
            }
        }
        Ok(())
    }
}
