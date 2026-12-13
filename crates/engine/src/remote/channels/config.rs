//! Respect existing OpenSSH control paths. Only sockets belonging to
//! Elsewhere may be used for additional SFTP subsystems.
use super::{Channels, Source};
use crate::{
    hosts::Destination,
    remote::openssh::{
        command,
        identity::{self, Identity},
    },
};
use anyhow::{Result, ensure};
use russh_sftp::client::RawSftpSession;
use std::{process::Stdio, time::Duration};
use tokio::process::{Child, Command};

pub(super) struct OpenSsh {
    directory: tempfile::TempDir,
    host: String,
    port: Option<u16>,
    login: Identity,
}

impl Channels {
    pub(in crate::remote) async fn configure(
        ssh: &mut Command,
        target: &Destination,
        login: Identity,
    ) -> Option<Self> {
        if !can_manage_socket(ssh, &target.host).await {
            return None;
        }
        let directory = tempfile::Builder::new()
            .prefix("elsewhere-")
            .tempdir()
            .ok()?;
        let socket = directory.path().join("mux");
        if !socket.is_absolute()
            || socket.as_os_str().len() > 85
            || socket.as_os_str().as_encoded_bytes().contains(&b'%')
        {
            return None;
        }
        ssh.args(["-v", "-oControlMaster=yes", "-oControlPersist=no", "-S"])
            .arg(socket);
        Some(Self::new(Source::OpenSsh(OpenSsh {
            directory,
            host: target.host.clone(),
            port: target.port,
            login,
        })))
    }
}

impl OpenSsh {
    pub fn repeatable(&self) -> bool {
        self.login.borrow().is_some()
    }

    pub async fn session(&self, independent: bool) -> Result<(RawSftpSession, Option<Child>)> {
        let mut ssh = command("", self.port)?;
        if independent {
            ensure!(self.repeatable());
            ssh.args([
                "-v",
                "-oControlPath=none",
                "-oStrictHostKeyChecking=yes",
                "-oPreferredAuthentications=publickey",
                "-oIdentityAgent=none",
                "-oPermitLocalCommand=no",
                "-oUpdateHostKeys=no",
            ])
            .env("SSH_ASKPASS_REQUIRE", "never");
        } else {
            ssh.args(["-F", "/dev/null", "-oProxyCommand=false", "-S"])
                .arg(self.directory.path().join("mux"));
        }
        let mut child = ssh
            .args([
                "-oControlMaster=no",
                "-oBatchMode=yes",
                "-s",
                "--",
                &self.host,
                "sftp",
            ])
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(if independent {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .spawn()?;
        let stream = tokio::io::join(child.stdout.take().unwrap(), child.stdin.take().unwrap());
        if let Some(stderr) = child.stderr.take() {
            let (events, mut login) = tokio::sync::watch::channel(None);
            tokio::spawn(identity::drain(stderr, events));
            let actual = login.wait_for(Option::is_some).await?;
            ensure!(*actual == *self.login.borrow(), "Different SSH identity");
        }
        Ok((RawSftpSession::new(stream), Some(child)))
    }
}

async fn can_manage_socket(ssh: &Command, host: &str) -> bool {
    let invocation = ssh.as_std();
    let mut query = Command::new(invocation.get_program());
    query
        .args(invocation.get_args())
        .args(["-G", "-s", "--", host, "sftp"])
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    let Ok(Ok(output)) = tokio::time::timeout(Duration::from_secs(1), query.output()).await else {
        return false;
    };
    output.status.success() && sharing_unused(&String::from_utf8_lossy(&output.stdout))
}

fn sharing_unused(config: &str) -> bool {
    let mut master_off = false;
    let mut persist_off = false;
    for line in config.lines() {
        let mut words = line.split_ascii_whitespace();
        match (words.next(), words.next()) {
            (Some("controlmaster"), Some("false" | "no")) => master_off = true,
            (Some("controlpersist"), Some("no" | "0" | "false")) => persist_off = true,
            (Some("controlmaster" | "controlpersist" | "controlpath"), _) => return false,
            _ => {}
        }
    }
    master_off && persist_off
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_unused_sharing_allows_a_private_master() {
        let defaults = "hostname fixture\ncontrolmaster false\ncontrolpersist no\n";
        assert!(sharing_unused(defaults));
        for other in [
            "",
            "controlmaster false\n",
            "controlmaster auto\ncontrolpersist no",
            "controlmaster no\ncontrolpersist 90",
            &format!("{defaults}controlpath /tmp/other"),
        ] {
            assert!(!sharing_unused(other));
        }
    }
}
