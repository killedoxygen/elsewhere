//! An authenticated control connection, its SFTP subsystems and a bounded
//! set of independent data connections. The control connection owns the pool.
mod batch;
#[cfg(unix)]
mod config;
mod copy;
pub use batch::Lane;
mod handles;
pub use handles::{File, Handles, Ready};

use anyhow::{Result, ensure};
use futures_util::future::join_all;
use russh_sftp::{
    client::{RawSftpSession, rawsession::Limits},
    extensions,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};
use tokio::{
    process::Child,
    sync::{OnceCell, Semaphore, watch},
    time::timeout,
};

pub const WAVE: usize = 3;
pub const BLOCK: usize = 128 * 1024;
pub const BATCH_FILES: usize = 24 * 1024 * 1024 / BLOCK;
type Worker = watch::Receiver<Option<Arc<Session>>>;

enum Source {
    BuiltIn(super::native::Opener),
    #[cfg(unix)]
    OpenSsh(config::OpenSsh),
}

pub struct Channels {
    source: Arc<Source>,
    sessions: OnceCell<Vec<Arc<Session>>>,
    workers: std::sync::OnceLock<Vec<Worker>>,
    expand: watch::Sender<usize>,
    permit: Arc<Semaphore>,
    batch: Semaphore,
    disabled: Arc<AtomicBool>,
}

struct Session {
    raw: RawSftpSession,
    _process: Option<Child>,
    dead: AtomicBool,
    files: Arc<Semaphore>,
    fsync: bool,
    copy_data: bool,
}

impl Source {
    fn repeatable(&self) -> bool {
        match self {
            Self::BuiltIn(opener) => opener.repeatable(),
            #[cfg(unix)]
            Self::OpenSsh(ssh) => ssh.repeatable(),
        }
    }

    async fn connect(&self, independent: bool, file_budget: u64) -> Result<Arc<Session>> {
        let (mut raw, child) = match self {
            Self::BuiltIn(opener) => (RawSftpSession::new(opener.open(independent).await?), None),
            #[cfg(unix)]
            Self::OpenSsh(ssh) => ssh.session(independent).await?,
        };
        let version = raw.init().await?;
        ensure!(
            version
                .extensions
                .get(extensions::LIMITS)
                .is_some_and(|v| v == "1")
        );
        let limits = Limits::from(raw.limits().await?);
        ensure!(
            limits.read_len.is_some_and(|n| n >= BLOCK as u64)
                && limits.write_len.is_some_and(|n| n >= BLOCK as u64)
                && limits.packet_len.is_some_and(|n| n >= (BLOCK + 512) as u64)
        );
        // Reserve room for bulk and directory handles on the same subsystem.
        let files = limits
            .open_handles
            .unwrap_or(16)
            .saturating_sub(4)
            .min(file_budget);
        let fsync = version
            .extensions
            .get(extensions::FSYNC)
            .is_some_and(|v| v == "1");
        let copy_data = version
            .extensions
            .get(copy::EXTENSION)
            .is_some_and(|v| v == "1");
        raw.set_limits(limits);
        raw.set_timeout(30);
        Ok(Arc::new(Session {
            raw,
            _process: child,
            dead: AtomicBool::default(),
            files: Arc::new(Semaphore::new(files as usize)),
            fsync,
            copy_data,
        }))
    }

    // SSH setup runs concurrently with the first ranges. A refused login
    // stays unavailable until reconnect, so it cannot cause a retry loop.
    fn worker(self: &Arc<Self>, mut expand: watch::Receiver<usize>, index: usize) -> Worker {
        let source = self.clone();
        let (send, receive) = watch::channel(None);
        tokio::spawn(async move {
            if expand
                .wait_for(|requested| *requested > index)
                .await
                .is_err()
            {
                return;
            }
            tokio::select! {
                _ = send.closed() => {},
                result = timeout(Duration::from_secs(8), source.connect(true, (BATCH_FILES / (2 * WAVE)) as u64)) => {
                    if let Ok(Ok(session)) = result { let _ = send.send(Some(session)); }
                }
            }
        });
        receive
    }
}

impl Channels {
    pub fn cold(&self) -> bool {
        self.sessions.get().is_none() && !self.disabled.load(Relaxed)
    }

    pub(super) fn native(opener: super::native::Opener) -> Self {
        Self::new(Source::BuiltIn(opener))
    }

    fn new(source: Source) -> Self {
        Self {
            source: Arc::new(source),
            sessions: OnceCell::new(),
            workers: Default::default(),
            expand: watch::channel(0).0,
            permit: Arc::new(Semaphore::new(1)),
            batch: Semaphore::new(BATCH_FILES),
            disabled: Arc::default(),
        }
    }

    pub async fn negotiate(&self, latency: Duration) {
        if latency >= Duration::from_millis(25) && self.source.repeatable() {
            self.workers.get_or_init(|| {
                (0..2 * WAVE)
                    .map(|index| self.source.worker(self.expand.subscribe(), index))
                    .collect()
            });
        }
        self.sessions
            .get_or_init(|| async {
                let count = if latency.as_millis() >= 50 { 8 } else { 4 };
                // Split capacity across subsystems. The batch semaphore
                // also covers idle workers lending a read handle.
                let per_channel = BATCH_FILES as u64 / count;
                let group = join_all((0..count).map(|_| self.source.connect(false, per_channel)));
                timeout(Duration::from_secs(5), group)
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .flatten()
                    .collect()
            })
            .await;
    }

    pub async fn prepare(&self, latency: Duration, failed: Arc<AtomicBool>) -> Option<Ready<'_>> {
        if self.disabled.load(Relaxed) {
            return None;
        }
        let permit = self.permit.clone().try_acquire_owned().ok()?;
        self.negotiate(latency).await;
        let sessions = self.sessions.get()?;
        if sessions.len() < 2 {
            self.disabled.store(true, Relaxed);
            return None;
        }
        Some(Ready {
            sessions,
            permit,
            latency,
            workers: self.workers.get().map_or(&[], Vec::as_slice),
            expand: self.expand.clone(),
            disabled: self.disabled.clone(),
            failed,
        })
    }

    pub fn shutdown(&self) {
        for worker in self.workers.get().into_iter().flatten() {
            if let Some(session) = worker.borrow().as_ref() {
                let _ = session.raw.close_session();
            }
        }
        self.disabled.store(true, Relaxed);
    }

    /// Break one extra channel, to see a transfer recover.
    #[cfg(all(any(test, feature = "fixtures"), target_os = "linux"))]
    pub fn interrupt_one(&self) -> Result<()> {
        let session = self
            .sessions
            .get()
            .and_then(|sessions| sessions.first())
            .ok_or_else(|| anyhow::anyhow!("No extra SFTP channel is active"))?;
        session.raw.close_session()?;
        Ok(())
    }
}
