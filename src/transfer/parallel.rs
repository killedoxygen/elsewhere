//! Share one scheduler across uploads, downloads and verification reads.
mod queue;
mod request;
mod start;
mod window;
use super::{Node, Pool, Progress, stream::Reader};
use crate::remote::channels::{BLOCK, Handles};
use anyhow::{Result, ensure};
use futures_util::{StreamExt, stream};
use queue::Queue;
use std::{
    io::{self, Cursor},
    sync::atomic::Ordering::Relaxed,
};
use tokio::io::AsyncReadExt;
use tokio_util::io::StreamReader;

const THRESHOLD: u64 = 16 * 1024 * 1024;

fn reader(handles: Handles, start: u64, size: u64) -> Reader {
    let blocks = stream::try_unfold(
        (Queue::new(handles, true, size), start),
        move |(mut queue, mut offset)| async move {
            loop {
                while offset < size {
                    let Some(path) = queue.available() else { break };
                    let length = (size - offset).min(BLOCK as u64) as usize;
                    queue.push(path, offset, length, None)?;
                    offset += length as u64;
                }
                if let Some((bytes, _)) = queue.pop() {
                    return Ok::<_, io::Error>(Some((Cursor::new(bytes), (queue, offset))));
                }
                if !queue.busy() && offset == size {
                    return Ok(None);
                }
                queue.receive().await?;
            }
        },
    );
    Box::new(StreamReader::new(blocks.boxed()))
}

pub(super) async fn upload(
    handles: Handles,
    input: &mut Reader,
    primary: &mut russh_sftp::client::fs::File,
    pos: u64,
    progress: &Progress,
) -> Result<u64> {
    let size = progress.source.get().unwrap().size;
    ensure!(pos <= size, "Partial file exceeds the source size");
    progress.striped.store(true, Relaxed);
    let mut queue = Queue::new(handles, false, size);
    if let Err(error) = send(&mut queue, input, pos, size, progress).await {
        let _ = queue.close().await;
        return Err(error);
    }
    let (close, sync) = tokio::join!(queue.close(), primary.sync_all());
    close?;
    sync?;
    Ok(size - pos)
}

async fn send(
    queue: &mut Queue,
    input: &mut Reader,
    pos: u64,
    size: u64,
    progress: &Progress,
) -> Result<()> {
    let mut buffer = vec![0; BLOCK];
    for offset in (pos..size).step_by(BLOCK) {
        progress.check()?;
        let length = (size - offset).min(BLOCK as u64) as usize;
        let bytes = &mut buffer[..length];
        let read = input.read_exact(bytes);
        tokio::pin!(read);
        loop {
            let next = queue.available();
            tokio::select! {
                result=queue.receive(), if queue.busy() => {
                    result?;
                    account(queue,progress)?;
                }
                result=&mut read, if next.is_some() => {
                    result?;
                    queue.push(next.unwrap(),offset,length,Some(bytes))?;
                    break;
                }
            }
        }
    }
    while queue.busy() {
        queue.receive().await?;
        account(queue, progress)?;
    }
    Ok(())
}

fn account(queue: &mut Queue, progress: &Progress) -> Result<()> {
    while let Some((_, length)) = queue.pop() {
        progress.bytes.fetch_add(length as u64, Relaxed);
    }
    progress.check()
}
