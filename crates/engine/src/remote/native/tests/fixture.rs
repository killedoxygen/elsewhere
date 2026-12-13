//! A small SSH server backed by one in-memory file per SFTP channel.
use super::*;
use russh::Channel;
use russh_sftp::protocol::{
    Data, File, FileAttributes, Handle as FileHandle, Name, OpenFlags, SftpHandle, SftpString,
    Status, StatusCode,
};
use std::collections::HashMap;
#[derive(Default)]
pub(super) struct Fixture(HashMap<ChannelId, Channel<server::Msg>>);

impl server::Handler for Fixture {
    type Error = anyhow::Error;
    async fn auth_password(&mut self, user: &str, password: &str) -> Result<server::Auth> {
        Ok(if (user, password) == ("alice", "fixture") {
            server::Auth::Accept
        } else {
            server::Auth::reject()
        })
    }

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: server::VerifiedPublicKey<'_>,
    ) -> Result<server::Auth> {
        let expected = PrivateKey::from(Ed25519Keypair::from_seed(&[9; 32]));
        Ok(
            if user == "alice" && key.public_key == expected.public_key() {
                server::Auth::Accept
            } else {
                server::Auth::reject()
            },
        )
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        _: &str,
        _: &str,
        response: Option<server::Response<'a>>,
    ) -> Result<server::Auth> {
        let Some(mut response) = response else {
            return Ok(server::Auth::Partial {
                name: "Fixture".into(),
                instructions: "Confirm this login".into(),
                prompts: vec![("First".into(), false), ("Second".into(), false)].into(),
            });
        };
        Ok(
            if response.next().as_deref() == Some(b"one")
                && response.next().as_deref() == Some(b"two")
            {
                server::Auth::Accept
            } else {
                server::Auth::reject()
            },
        )
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<server::Msg>,
        reply: server::ChannelOpenHandle,
        _: &mut server::Session,
    ) -> Result<()> {
        self.0.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        id: ChannelId,
        name: &str,
        session: &mut server::Session,
    ) -> Result<()> {
        if name != "sftp" {
            session.channel_failure(id)?;
            return Ok(());
        }
        let stream = self.0.remove(&id).unwrap().into_stream();
        session.channel_success(id)?;
        russh_sftp::server::run(stream, Files::default()).await;
        Ok(())
    }
}

#[derive(Default)]
struct Files {
    listed: bool,
    data: Vec<u8>,
}

fn ok(id: u32) -> Status {
    Status {
        id,
        status_code: StatusCode::Ok,
        error_message: String::new(),
        language_tag: String::new(),
    }
}

impl russh_sftp::server::Handler for Files {
    type Error = StatusCode;
    fn unimplemented(&self) -> StatusCode {
        StatusCode::OpUnsupported
    }

    async fn realpath(&mut self, id: u32, _: SftpString) -> Result<Name, StatusCode> {
        Ok(Name {
            id,
            files: vec![File::dummy("/studio")],
        })
    }

    async fn opendir(&mut self, id: u32, _: SftpString) -> Result<FileHandle, StatusCode> {
        self.listed = false;
        Ok(FileHandle {
            id,
            handle: "dir".into(),
        })
    }

    async fn readdir(&mut self, id: u32, _: SftpHandle) -> Result<Name, StatusCode> {
        if std::mem::replace(&mut self.listed, true) {
            return Err(StatusCode::Eof);
        }
        Ok(Name {
            id,
            files: vec![File::new(
                "studio-notes.txt",
                FileAttributes {
                    permissions: Some(0o100644),
                    size: Some(0),
                    mtime: Some(1738339200),
                    ..FileAttributes::empty()
                },
            )],
        })
    }

    async fn open(
        &mut self,
        id: u32,
        _: SftpString,
        _: OpenFlags,
        _: FileAttributes,
    ) -> Result<FileHandle, StatusCode> {
        Ok(FileHandle {
            id,
            handle: "file".into(),
        })
    }

    async fn close(&mut self, id: u32, _: SftpHandle) -> Result<Status, StatusCode> {
        Ok(ok(id))
    }

    async fn write(
        &mut self,
        id: u32,
        _: SftpHandle,
        offset: u64,
        data: Vec<u8>,
    ) -> Result<Status, StatusCode> {
        if offset != self.data.len() as u64 {
            return Err(StatusCode::Failure);
        }
        self.data.extend(data);
        Ok(ok(id))
    }

    async fn read(
        &mut self,
        id: u32,
        _: SftpHandle,
        offset: u64,
        len: u32,
    ) -> Result<Data, StatusCode> {
        let data = self
            .data
            .get(offset as usize..)
            .filter(|s| !s.is_empty())
            .ok_or(StatusCode::Eof)?;
        Ok(Data {
            id,
            data: data[..data.len().min(len as usize)].to_vec(),
        })
    }
}

pub(super) fn server_config(seed: u8) -> Arc<server::Config> {
    let key = PrivateKey::from(Ed25519Keypair::from_seed(&[seed; 32]));
    Arc::new(server::Config {
        keys: vec![key],
        auth_rejection_time: Duration::ZERO,
        auth_rejection_time_initial: Some(Duration::ZERO),
        ..Default::default()
    })
}
