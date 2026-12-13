//! OpenSSH verifies trust itself. Only pool public-key logins for which
//! OpenSSH also reports the same endpoint, server key and accepted identity.
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    process::ChildStderr,
    sync::watch,
};

#[derive(Default, Debug, PartialEq, Eq)]
pub(in crate::remote) struct Login {
    endpoint: String,
    peer: String,
    server: String,
    key: String,
}

#[cfg(unix)]
pub(in crate::remote) type Identity = watch::Receiver<Option<Login>>;

impl Login {
    fn observe(&mut self, line: &str) -> bool {
        if let Some(target) = line.strip_prefix("debug1: Authenticating to ") {
            *self = Self {
                endpoint: target.to_owned(),
                ..Default::default()
            };
        } else if let Some(host) = line.strip_prefix("debug1: Server host key: ") {
            self.server = host.to_owned();
        } else if let Some(key) = line.strip_prefix("debug1: Server accepts key: ") {
            self.key = key
                .split_ascii_whitespace()
                .find(|word| word.starts_with("SHA256:"))
                .unwrap_or_default()
                .into();
        }
        if line.starts_with("Authenticated to ") {
            self.peer = line.into();
        }
        line.starts_with("Authenticated to ")
            && line.ends_with(" using \"publickey\".")
            && self.server.contains(" SHA256:")
            && !self.endpoint.is_empty()
            && !self.key.is_empty()
    }
}

// Drain diagnostics for the lifetime of the child. Keep only a bounded
// error message for the UI, never the verbose authentication transcript.
pub(in crate::remote) async fn drain(
    stderr: ChildStderr,
    identity: watch::Sender<Option<Login>>,
) -> String {
    let mut input = BufReader::new(stderr);
    let mut login = Login::default();
    let mut authenticated = false;
    let mut line = Vec::new();
    let mut last = Vec::new();
    while let Ok(n) = (&mut input).take(8192).read_until(b'\n', &mut line).await {
        if n == 0 {
            break;
        }
        let text = String::from_utf8_lossy(&line);
        let text = text.trim_end();
        if !authenticated && login.observe(text) {
            authenticated = true;
            let _ = identity.send(Some(std::mem::take(&mut login)));
        }
        if !text.starts_with("debug1:")
            && !text.starts_with("OpenSSH_")
            && !text.starts_with("Authenticated to ")
        {
            last.extend_from_slice(&line);
            last.drain(..last.len().saturating_sub(8192));
        }
        line.clear();
    }
    String::from_utf8_lossy(&last).trim().to_owned()
}
