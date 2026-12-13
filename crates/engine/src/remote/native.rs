//! SSH transport for direct SFTP connections.
mod auth;
mod known;
mod prompt;
mod worker;
pub(super) use worker::Opener;
mod trust;
pub use prompt::{Answer, Challenge, LoginStopped, Prompt, Question};

use super::Remote;
use crate::hosts::Destination;
use anyhow::{Context, Result, bail};
pub(super) use prompt::Prompter;
use russh::{
    ChannelId, ChannelMsg, ChannelStream, Disconnect, client, keys::PublicKeyOrCertificate,
};
use russh_sftp::client::SftpSession;
use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
    sync::oneshot,
    time::timeout,
};
use trust::Trust;

type Handle = client::Handle<Client>;

struct Client {
    trust: Trust,
    ui: Prompter,
    primary: Arc<OnceLock<ChannelId>>,
    verified: Option<oneshot::Sender<String>>,
    end: Option<oneshot::Sender<()>>,
}

impl client::Handler for Client {
    type Error = anyhow::Error;
    async fn check_server_key(&mut self, server: &PublicKeyOrCertificate) -> Result<bool> {
        let PublicKeyOrCertificate::PublicKey { key, .. } = server else {
            return Err(LoginStopped(
                "Server certificates require system OpenSSH. Select it in Settings.".into(),
            )
            .into());
        };
        let fingerprint = self.trust.verify(key, &self.ui).await?;
        if let Some(verified) = self.verified.take() {
            let _ = verified.send(fingerprint);
        }
        Ok(true)
    }
    async fn channel_close(&mut self, channel: ChannelId, _: &mut client::Session) -> Result<()> {
        if self.primary.get() == Some(&channel) {
            self.end.take();
        }
        Ok(())
    }
    async fn channel_eof(
        &mut self,
        channel: ChannelId,
        session: &mut client::Session,
    ) -> Result<()> {
        self.channel_close(channel, session).await
    }
}

pub(super) async fn connect(
    target: Destination,
    prompt: Prompt,
) -> Result<(Remote, oneshot::Receiver<()>)> {
    let (user, host) = match target.host.split_once('@') {
        Some((user, host)) => (user.to_owned(), host),
        None => (
            whoami::username().context("Enter a username before the host")?,
            target.host.as_str(),
        ),
    };
    let port = target.port.unwrap_or(22);
    let trust = Trust::new(host, port)?;
    let display = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_owned()
    };
    let ui = Prompter {
        endpoint: format!("{user}@{display}:{port}"),
        send: prompt,
    };
    let stream = timeout(Duration::from_secs(20), TcpStream::connect((host, port)))
        .await
        .context("Connection timed out")??;
    stream.set_nodelay(true)?;
    let peer = stream.peer_addr()?;
    handshake(stream, trust, &user, ui, Some(peer)).await
}

fn config() -> Arc<client::Config> {
    Arc::new(client::Config {
        keepalive_interval: Some(Duration::from_secs(15)),
        keepalive_max: 2,
        window_size: 8 * 1024 * 1024,
        ..Default::default()
    })
}

async fn handshake(
    stream: impl AsyncRead + AsyncWrite + Unpin + Send + 'static,
    trust: Trust,
    user: &str,
    ui: Prompter,
    peer: Option<std::net::SocketAddr>,
) -> Result<(Remote, oneshot::Receiver<()>)> {
    let primary = Arc::new(OnceLock::new());
    let (end, mut ended) = oneshot::channel();
    let (verified, mut identity) = oneshot::channel();
    let handler = Client {
        trust: trust.clone(),
        ui: ui.clone(),
        primary: primary.clone(),
        end: Some(end),
        verified: Some(verified),
    };
    let mut handle = timeout(
        Duration::from_secs(180),
        client::connect_stream(config(), stream, handler),
    )
    .await
    .context("SSH handshake timed out")??;
    let fingerprint = identity.try_recv().context("No verified server identity")?;
    let account = format!("sftp://{}#{fingerprint}", ui.endpoint);
    let login = tokio::select! {
        result = auth::login(&mut handle, user, &ui, &account) => result.map_err(|e| LoginStopped(format!("{e:#}")))?,
        _ = &mut ended => bail!("The server closed the connection during sign-in."),
    };
    let channel = subsystem(&handle, Some(&primary)).await?;
    let sftp = timeout(
        Duration::from_secs(30),
        SftpSession::new_with_config(channel, super::sftp_config()),
    )
    .await
    .context("SFTP startup timed out")??;
    let (mut remote, mut shutdown) = Remote::session(sftp, Some(fingerprint.clone()));
    remote.account = Some(account);
    remote.pending = std::sync::Mutex::new(login.pending);
    let handle = Arc::new(handle);
    let opener = Opener::new(handle.clone(), peer, user, trust, fingerprint, login.signer);
    remote.channels = Some(super::channels::Channels::native(opener));
    let (notify, exit) = oneshot::channel();
    tokio::spawn(async move {
        tokio::select! {
            _=shutdown.changed()=>{},
            _=ended=>{},
        }
        drop(shutdown);
        let _ = notify.send(());
        let _ = timeout(
            Duration::from_secs(2),
            handle.disconnect(Disconnect::ByApplication, "Closing Elsewhere session", ""),
        )
        .await;
    });
    Ok((remote, exit))
}

async fn subsystem(
    handle: &Handle,
    primary: Option<&OnceLock<ChannelId>>,
) -> Result<ChannelStream<client::Msg>> {
    timeout(Duration::from_secs(20), async {
        let mut channel = handle.channel_open_session().await?;
        if let Some(id) = primary {
            let _ = id.set(channel.id());
        }
        channel.request_subsystem(true, "sftp").await?;
        loop {
            match channel.wait().await {
                Some(ChannelMsg::Success) => return Ok(channel.into_stream()),
                Some(ChannelMsg::Failure | ChannelMsg::Close | ChannelMsg::Eof) | None => {
                    bail!("This server did not accept the SFTP subsystem.")
                }
                _ => {}
            }
        }
    })
    .await
    .context("Opening the SFTP channel timed out")?
}

#[cfg(test)]
mod tests;
