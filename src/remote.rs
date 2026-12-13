use crate::hosts::Destination;
use anyhow::{Context, Result, bail};
use russh_sftp::client::{Config, SftpSession};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::oneshot;

pub struct Remote {
    pub sftp: SftpSession,
    // Dropping the last session reference wakes the process owner.
    _shutdown: oneshot::Sender<()>,
}

impl Remote {
    pub fn closed(&self) -> bool {
        self._shutdown.is_closed()
    }

    pub async fn connect(target: &str) -> Result<(Self, oneshot::Receiver<()>)> {
        let (prefix, target) = crate::destination::wsl::split(target)?;
        let target = Destination::parse(target)?;
        let mut ssh = crate::destination::wsl::command(prefix)?;
        ssh.args([
            "-T",
            "-oClearAllForwardings=yes",
            "-oRemoteCommand=none",
            "-oForwardAgent=no",
            "-oServerAliveInterval=15",
            "-oServerAliveCountMax=2",
        ]);
        if let Some(port) = target.port {
            ssh.arg("-p").arg(port.to_string());
        }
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
        #[cfg(windows)]
        ssh.creation_flags(0x08000000); // CREATE_NO_WINDOW
        Self::start(ssh).await
    }

    pub(crate) async fn start(mut command: Command) -> Result<(Self, oneshot::Receiver<()>)> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .context("Could not start OpenSSH. Check that ssh is installed and on PATH")?;
        let stream = tokio::io::join(child.stdout.take().unwrap(), child.stdin.take().unwrap());
        let mut stderr = child.stderr.take().unwrap();
        let errors = tokio::spawn(async move {
            let mut last = Vec::new();
            let mut buf = [0; 4096];
            while let Ok(n) = stderr.read(&mut buf).await {
                if n == 0 {
                    break;
                }
                last.extend_from_slice(&buf[..n]);
                if last.len() > 8192 {
                    last.drain(..last.len() - 8192);
                }
            }
            String::from_utf8_lossy(&last).trim().to_owned()
        });
        let config = Config {
            request_timeout_secs: 120,
            ..Default::default()
        };
        let session = tokio::select! {
            result = SftpSession::new_with_config(stream, config) => result.context("SFTP handshake failed"),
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
                    bail!("{message}");
                }
                return Err(err);
            }
        };
        sftp.set_timeout(30);
        let (shutdown, stop) = oneshot::channel();
        let (notify, exited) = oneshot::channel();
        tokio::spawn(async move {
            tokio::select! {
                _ = stop => { let _ = child.kill().await; }
                _ = child.wait() => { let _ = notify.send(()); }
            }
        });
        Ok((
            Self {
                sftp,
                _shutdown: shutdown,
            },
            exited,
        ))
    }
}
