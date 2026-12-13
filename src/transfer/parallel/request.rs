//! One SFTP request and the information needed to match its reply.
use crate::remote::channels::File;
use futures_util::{FutureExt, future::BoxFuture};
use russh_sftp::client::error::Error;
use std::sync::Arc;

pub(super) type Pending = BoxFuture<'static, Reply>;

pub(super) struct Reply {
    pub path: usize,
    pub offset: u64,
    pub result: Result<Vec<u8>, Error>,
}

pub(super) fn write(file: &File, path: usize, offset: u64, bytes: &[u8]) -> Result<Pending, Error> {
    let (session, handle) = file.request();
    let ack = session.write_nowait(handle.as_bytes(), offset, bytes)?;
    Ok(async move {
        Reply {
            path,
            offset,
            result: ack.await.map(|_| Vec::new()),
        }
    }
    .boxed())
}

pub(super) fn read(file: Arc<File>, path: usize, offset: u64, length: usize) -> Pending {
    async move {
        Reply {
            path,
            offset,
            result: file.read_range(offset, length).await,
        }
    }
    .boxed()
}
