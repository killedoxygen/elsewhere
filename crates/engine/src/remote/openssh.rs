//! System OpenSSH adapter for SSH configuration, WSL and managed connections.
pub(super) mod identity;
use super::{Remote, native::LoginStopped, sftp_config};
use crate::hosts::Destination;
use anyhow::{Context, Result, bail};
use russh_sftp::client::SftpSession;
use std::{process::Stdio, time::Duration};
use tokio::{process::Command, sync::oneshot};

pub(super) fn command(prefix: &str, port: Option<u16>) -> Result<Command> {
    let mut ssh = crate::address::wsl::command(prefix)?;
    ssh.args([
        "-T",
        "-oClearAllForwardings=yes",
        "-oRemoteCommand=none",
        "-oForwardAgent=no",
        "-oServerAliveInterval=15",
        "-oServerAliveCountMax=2",
    ]);
    if let Some(port) = port {
        ssh.arg("-p").arg(port.to_string());
    }
    #[cfg(windows)]
    ssh.creation_flags(0x08000000);
    Ok(ssh)
}

impl Remote {
    /// Open a session through the system's `ssh`, which reads the user's own configuration.
    pub async fn connect(target: &str) -> Result<(Self, oneshot::Receiver<()>)> {
        let (prefix, target) = crate::address::wsl::split(target)?;
        let target = Destination::parse(target)?;
        let mut ssh = command(prefix, target.port)?;
        let (events, identity) = tokio::sync::watch::channel(None);
        #[cfg(not(unix))]
        drop(identity);
        #[cfg(unix)]
        let channels = super::channels::Channels::configure(&mut ssh, &target, identity).await;
        ssh.args(["-s", "--", &target.host, "sftp"]);
        // Reserve stdin/stdout exclusively for SFTP. Honor a configured prompt
        // helper, otherwise let this executable answer OpenSSH's askpass calls.
        if std::env::var_os("SSH_ASKPASS").is_none() {
            ssh.env("SSH_ASKPASS", std::env::current_exe()?)
                .env("ELSEWHERE_ASKPASS", "1");
        }
        if std::env::var_os("SSH_ASKPASS_REQUIRE").is_none() {
            ssh.env("SSH_ASKPASS_REQUIRE", "force");
        }
        let result = Self::launch(ssh, events).await?;
        #[cfg(unix)]
        let result = {
            let (mut session, exit) = result;
            session.channels = channels;
            (session, exit)
        };
        Ok(result)
    }

    /// Speak SFTP to any command, such as a local `sftp-server`.
    #[cfg(any(test, feature = "fixtures"))]
    pub async fn start(command: Command) -> Result<(Self, oneshot::Receiver<()>)> {
        Self::launch(command, tokio::sync::watch::channel(None).0).await
    }

    async fn launch(
        mut command: Command,
        identity: tokio::sync::watch::Sender<Option<identity::Login>>,
    ) -> Result<(Self, oneshot::Receiver<()>)> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .context("System OpenSSH is unavailable. Use a direct address with built-in SSH, or install OpenSSH for SSH config aliases and WSL.")?;
        let stream = tokio::io::join(child.stdout.take().unwrap(), child.stdin.take().unwrap());
        let errors = tokio::spawn(identity::drain(child.stderr.take().unwrap(), identity));
        let session = tokio::select! {
            result = SftpSession::new_with_config(stream, sftp_config()) => result.context("SFTP handshake failed"),
            _ = child.wait() => Err(anyhow::anyhow!("SSH closed the connection")),
        };
        let sftp = match session {
            Ok(session) => session,
            Err(err) => {
                let _ = child.start_kill();
                if let Ok(Ok(message)) =
                    tokio::time::timeout(Duration::from_millis(300), errors).await
                    && !message.is_empty()
                {
                    // OpenSSH uses the same exit status for outages and rejected logins.
                    let lower = message.to_ascii_lowercase();
                    if lower.contains("permission denied")
                        || lower.contains("too many authentication failures")
                        || lower.contains("host key verification failed")
                        || lower.contains("remote host identification has changed")
                    {
                        return Err(LoginStopped(message).into());
                    }
                    bail!("{message}");
                }
                return Err(err);
            }
        };
        let (session, mut stop) = Self::session(sftp, None);
        let (notify, exited) = oneshot::channel();
        tokio::spawn(async move {
            tokio::select! {
                _ = stop.changed() => { let _ = child.kill().await; }
                _ = child.wait() => {}
            }
            let _ = notify.send(());
        });
        Ok((session, exited))
    }
}
