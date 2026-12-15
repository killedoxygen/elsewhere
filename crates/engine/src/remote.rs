//! Session ownership and SFTP tuning are shared by both SSH transports.
pub mod channels;
pub mod native;
mod openssh;
pub mod storage;
pub mod vault;
use crate::address::service::{Address, Protocol};
use crate::{hosts::Destination, transfer::Stamp};
use anyhow::Result;
use russh_sftp::{
    client::{Config, SftpSession, error::Error},
    protocol::StatusCode,
};
use std::time::Duration;
use tokio::sync::{oneshot, watch};

enum Backend {
    Sftp(SftpSession),
    Storage(Box<storage::Storage>),
}

pub struct Remote {
    pub channels: Option<channels::Channels>,
    backend: Backend,
    pub account: Option<String>,
    pending: std::sync::Mutex<Option<vault::Pending>>,
    /// Only the built-in SSH handshake exposes the verified server key.
    pub fingerprint: Option<String>,
    round_trip: std::sync::OnceLock<Duration>,
    pub large_files: tokio::sync::Semaphore,
    /// Bound traversal and speculative metadata across concurrent folder jobs.
    pub folder_lookups: tokio::sync::Semaphore,
    pub folder_files: tokio::sync::Semaphore,
    // Dropping the last reference wakes the transport owner.
    shutdown: watch::Sender<bool>,
}

/// Filesystem operations shared by browsing, editing and transfers.
impl Remote {
    pub(crate) async fn stat(&self, path: &str) -> Result<Option<Stamp>> {
        match &self.backend {
            Backend::Storage(s) => s.stat(path).await,
            Backend::Sftp(s) => match s.symlink_metadata(path).await {
                Ok(meta) => Ok(Some(Stamp::from_sftp(&meta))),
                Err(Error::Status(s)) if s.status_code == StatusCode::NoSuchFile => Ok(None),
                Err(e) => Err(e.into()),
            },
        }
    }

    pub(crate) async fn mkdir(&self, path: &str) -> Result<()> {
        match &self.backend {
            Backend::Storage(s) => s.mkdir(path).await,
            Backend::Sftp(s) => Ok(s.create_dir(path).await?),
        }
    }

    pub(crate) async fn rename(&self, from: &str, to: &str) -> Result<()> {
        match &self.backend {
            Backend::Storage(s) => s.rename(from, to).await,
            Backend::Sftp(s) => Ok(s.rename(from, to).await?),
        }
    }

    pub(crate) async fn remove(&self, path: &str, folder: bool) -> Result<()> {
        match &self.backend {
            Backend::Storage(s) => s.remove(path, folder).await,
            Backend::Sftp(s) if folder => Ok(s.remove_dir(path).await?),
            Backend::Sftp(s) => Ok(s.remove_file(path).await?),
        }
    }
}

impl Remote {
    /// Time the home lookup already needed for browsing. Authentication
    /// and interactive prompts must not count toward network latency.
    pub async fn home(&self) -> Result<String> {
        let start = std::time::Instant::now();
        let path = match &self.backend {
            Backend::Sftp(s) => s.canonicalize(".").await?,
            Backend::Storage(s) => s.home.clone(),
        };
        let _ = self.round_trip.set(start.elapsed());
        Ok(path)
    }

    pub fn sftp(&self) -> Result<&SftpSession> {
        match &self.backend {
            Backend::Sftp(s) => Ok(s),
            _ => anyhow::bail!("This operation requires SFTP."),
        }
    }

    pub fn storage(&self) -> Option<&storage::Storage> {
        match &self.backend {
            Backend::Storage(s) => Some(s),
            _ => None,
        }
    }

    pub async fn confirm_login(&self) -> Result<()> {
        let pending = self.pending.lock().unwrap().take();
        if let Some(save) = pending {
            save.commit().await?
        }
        Ok(())
    }

    pub fn latency(&self) -> Duration {
        self.round_trip.get().copied().unwrap_or_default()
    }

    pub fn transport(&self) -> Transport {
        if let Some(s) = self.storage() {
            Transport::Storage(s.protocol)
        } else if self.fingerprint.is_some() {
            Transport::BuiltIn
        } else {
            Transport::OpenSsh
        }
    }

    pub fn closed(&self) -> bool {
        *self.shutdown.borrow() || self.shutdown.is_closed()
    }

    /// Stop this transport and notify users of the disconnected session.
    pub fn abort(&self) {
        if let Some(pool) = &self.channels {
            pool.shutdown();
        }
        self.shutdown.send_replace(true);
    }

    fn session(sftp: SftpSession, fingerprint: Option<String>) -> (Self, watch::Receiver<bool>) {
        sftp.set_timeout(30);
        Self::with_backend(Backend::Sftp(sftp), fingerprint)
    }

    fn with_backend(
        backend: Backend,
        fingerprint: Option<String>,
    ) -> (Self, watch::Receiver<bool>) {
        let (shutdown, stop) = watch::channel(false);
        (
            Self {
                fingerprint,
                backend,
                account: None,
                pending: Default::default(),
                round_trip: Default::default(),
                large_files: tokio::sync::Semaphore::new(4),
                folder_lookups: tokio::sync::Semaphore::new(crate::transfer::PARALLEL_FILES),
                folder_files: tokio::sync::Semaphore::new(crate::transfer::MAX_PENDING_FILES),
                channels: None,
                shutdown,
            },
            stop,
        )
    }
}

fn sftp_config() -> Config {
    Config {
        request_timeout_secs: 120,
        // Keep several MiB in flight on a high-latency connection. Leave
        // room for framing so a 128 KiB buffer fits in one WRITE when the
        // server permits it. The client also enforces negotiated limits.
        max_write_packet_len: 128 * 1024 + 256,
        max_concurrent_writes: 64,
        max_concurrent_reads: 32,
        ..Default::default()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Transport {
    BuiltIn,
    OpenSsh,
    Storage(Protocol),
}

impl Transport {
    pub fn label(self) -> &'static str {
        match self {
            Self::BuiltIn => "Built-in SSH",
            Self::OpenSsh => "System OpenSSH",
            Self::Storage(p) => p.label(),
        }
    }

    pub fn choose(address: &str, system: bool, aliases: &[crate::hosts::Host]) -> Self {
        if let Some(p) = Protocol::from_address(address) {
            return Self::Storage(p);
        }
        if system || address.starts_with("wsl://") {
            return Self::OpenSsh;
        }
        if let Ok(target) = Destination::parse(address)
            && let Some(alias) = alias_for(&target, aliases)
            && alias.resolve(&target).is_none()
        {
            return Self::OpenSsh;
        }
        Self::BuiltIn
    }
}

fn alias_for<'a>(
    target: &Destination,
    aliases: &'a [crate::hosts::Host],
) -> Option<&'a crate::hosts::Host> {
    let name = target.host.rsplit('@').next()?;
    aliases.iter().find(|h| h.alias.eq_ignore_ascii_case(name))
}

impl Remote {
    /// Select a transport once, before dialing. Never change identity policy
    /// after a failed connection. CLI startup can precede picker discovery.
    pub async fn open(
        address: &str,
        system: bool,
        ui: native::Prompt,
    ) -> Result<(Self, oneshot::Receiver<()>)> {
        Self::open_with_policy(address, system, ui, true).await
    }

    pub async fn open_native(
        address: &str,
        ui: native::Prompt,
    ) -> Result<(Self, oneshot::Receiver<()>)> {
        Self::open_with_policy(address, false, ui, false).await
    }

    async fn open_with_policy(
        address: &str,
        system: bool,
        ui: native::Prompt,
        allow_system: bool,
    ) -> Result<(Self, oneshot::Receiver<()>)> {
        let aliases = if Protocol::from_address(address).is_some() || system {
            Vec::new()
        } else {
            tokio::task::spawn_blocking(crate::hosts::discover).await?
        };
        match Transport::choose(address, system, &aliases) {
            Transport::BuiltIn => {
                let target = Destination::parse(address)?;
                let target = alias_for(&target, &aliases)
                    .and_then(|alias| alias.resolve(&target))
                    .unwrap_or(target);
                native::connect(target, ui).await
            }
            Transport::Storage(_) => {
                let a = Address::parse(address)?;
                let (storage, pending) = storage::Storage::connect(&a, ui).await?;
                let (mut session, mut stop) =
                    Self::with_backend(Backend::Storage(Box::new(storage)), None);
                if !a.cleartext && !a.user.is_empty() {
                    session.account = Some(a.session)
                }
                session.pending = std::sync::Mutex::new(pending);
                let (notify, exit) = oneshot::channel();
                tokio::spawn(async move {
                    let _ = stop.changed().await;
                    let _ = notify.send(());
                });
                Ok((session, exit))
            }
            Transport::OpenSsh if allow_system => Self::connect(address).await,
            Transport::OpenSsh => anyhow::bail!(
                "This route needs system OpenSSH. Use a direct address for unattended transfers."
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_connections_do_not_require_an_executable() {
        let aliases = [crate::hosts::Host {
            alias: "studio".into(),
            ..Default::default()
        }];
        assert_eq!(
            Transport::choose("example.test", false, &aliases),
            Transport::BuiltIn
        );
        assert_eq!(
            Transport::choose("::1", false, &aliases),
            Transport::BuiltIn
        );
        assert_eq!(
            Transport::choose("alice@Studio:2200", false, &aliases),
            Transport::OpenSsh
        );
        assert_eq!(
            Transport::choose("wsl://Distro/studio", false, &[]),
            Transport::OpenSsh
        );
        assert_eq!(
            Transport::choose("example.test", true, &[]),
            Transport::OpenSsh
        );
    }
}
