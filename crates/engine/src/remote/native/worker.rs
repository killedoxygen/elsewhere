//! A data connection dials the primary's resolved address, verifies the
//! original host key and authenticates with the selected session key.
use super::{Client, Handle, Prompter, Trust, config, subsystem};
use anyhow::{Context, Result, ensure};
use russh::{ChannelStream, client, keys::PrivateKeyWithHashAlg};
use std::{net::SocketAddr, sync::Arc};
use tokio::{net::TcpStream, sync::oneshot};

pub(in crate::remote) struct Opener {
    primary: Arc<Handle>,
    worker: Option<Worker>,
}

struct Worker {
    peer: SocketAddr,
    signer: PrivateKeyWithHashAlg,
    user: String,
    trust: Trust,
    fingerprint: String,
}

impl Opener {
    pub(super) fn new(
        primary: Arc<Handle>,
        peer: Option<SocketAddr>,
        user: &str,
        trust: Trust,
        fingerprint: String,
        key: Option<PrivateKeyWithHashAlg>,
    ) -> Self {
        Self {
            primary,
            worker: peer.zip(key).map(|(peer, signer)| Worker {
                peer,
                signer,
                user: user.into(),
                trust,
                fingerprint,
            }),
        }
    }

    pub fn repeatable(&self) -> bool {
        self.worker.is_some()
    }

    pub async fn open(&self, independent: bool) -> Result<ChannelStream<client::Msg>> {
        if !independent {
            return subsystem(&self.primary, None).await;
        }
        let worker = self
            .worker
            .as_ref()
            .context("An interactive login is required")?;
        let socket = TcpStream::connect(worker.peer).await?;
        socket.set_nodelay(true)?;
        let (verified, mut identity) = oneshot::channel();
        let handler = Client {
            trust: worker.trust.clone(),
            ui: Prompter {
                endpoint: worker.peer.to_string(),
                send: Arc::new(drop),
            },
            primary: Default::default(),
            verified: Some(verified),
            end: None,
        };
        let mut handle = client::connect_stream(config(), socket, handler).await?;
        ensure!(
            identity.try_recv()? == worker.fingerprint,
            "Server identity changed"
        );
        ensure!(
            handle
                .authenticate_publickey(&worker.user, worker.signer.clone())
                .await?
                .success(),
            "Additional connection requires interaction"
        );
        subsystem(&handle, None).await
    }
}
