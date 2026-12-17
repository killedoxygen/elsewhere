//! A document may be gigabytes long. Keep a small working set around
//! PDFium's seeks to the header, cross-reference table and page content.
use crate::{
    remote::{Remote, storage::RangeRead},
    transfer::{Node, Pool},
};
use anyhow::{Context, Result, ensure};
use std::{collections::VecDeque, io::SeekFrom, sync::Arc};
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncSeekExt},
};

// Fit one full OpenSSH read, leaving space for the packet overhead.
const BLOCK: usize = 255 * 1024;
const CACHE_BLOCKS: usize = 32;
const STREAM_LIMIT: u64 = 256 * 1024 * 1024;
const READ_LIMIT: usize = 96 * 1024 * 1024;

enum Input {
    File(File),
    Sftp(Box<russh_sftp::client::fs::File>, Arc<Remote>),
    Storage {
        remote: Arc<Remote>,
        path: String,
        revision: Option<String>,
    },
}

pub(super) struct Source {
    input: Input,
    pub(super) size: u64,
    blocks: VecDeque<(u64, Vec<u8>)>,
    pub(super) fetched: usize,
}

impl Source {
    pub async fn open(file: Node, pool: Pool, size: u64) -> Result<Self> {
        let input = match file {
            Node::Local(path) => {
                let mut options = File::options();
                options.read(true);
                #[cfg(unix)]
                options.custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK);
                let file = options.open(path).await?;
                let meta = file.metadata().await?;
                ensure!(meta.is_file() && meta.len() == size, "The file changed.");
                Input::File(file)
            }
            Node::Remote(host, path) => {
                let remote = pool.get(&host).context("Disconnected")?.clone();
                if remote.storage().is_some() {
                    Input::Storage {
                        remote,
                        path,
                        revision: None,
                    }
                } else {
                    Input::Sftp(Box::new(remote.sftp()?.open(path).await?), remote)
                }
            }
        };
        Ok(Self {
            input,
            size,
            blocks: VecDeque::new(),
            fetched: 0,
        })
    }

    async fn fetch(&mut self, start: u64) -> Result<Vec<u8>> {
        let len = (self.size - start).min(BLOCK as u64) as usize;
        self.fetched += len;
        ensure!(self.fetched <= READ_LIMIT, "PDF page needs too much data.");
        let mut bytes = vec![0; len];
        if let Input::Storage {
            remote,
            path,
            revision,
        } = &mut self.input
        {
            let storage = remote.storage().context("Disconnected")?;
            if self.size <= BLOCK as u64 {
                storage.reader(path).await?.read_exact(&mut bytes).await?;
                return Ok(bytes);
            }
            let response = storage
                .range(path, start..start + len as u64, self.size, revision)
                .await?;
            if let RangeRead::Block(mut reader) = response {
                reader.read_exact(&mut bytes).await?;
                return Ok(bytes);
            }
            // Without conditional ranges, take a single bounded snapshot.
            // Never mix one with blocks from an earlier response.
            ensure!(revision.is_none(), "The PDF changed. Reopen the preview.");
            ensure!(
                self.size <= STREAM_LIMIT,
                "Download this PDF to preview it. The server requires a full download over 256 MiB."
            );
            let reader = if let RangeRead::Full(reader) = response {
                reader
            } else {
                storage.reader(path).await?
            };
            let mut reader = reader.take(self.size + 1);
            let mut file = File::from_std(tokio::task::spawn_blocking(tempfile::tempfile).await??);
            ensure!(
                tokio::io::copy(&mut reader, &mut file).await? == self.size,
                "The PDF changed."
            );
            self.input = Input::File(file);
        }
        match &mut self.input {
            Input::File(file) => {
                file.seek(SeekFrom::Start(start)).await?;
                file.read_exact(&mut bytes).await?;
            }
            Input::Sftp(file, _session) => {
                // Seek again on short packets to suppress the transfer
                // reader's speculative 32-request window on random reads.
                let mut done = 0;
                while done < len {
                    file.seek(SeekFrom::Start(start + done as u64)).await?;
                    let n = file.read(&mut bytes[done..]).await?;
                    ensure!(n != 0, "The PDF changed.");
                    done += n;
                }
            }
            Input::Storage { .. } => unreachable!(),
        }
        Ok(bytes)
    }

    pub async fn read(&mut self, mut offset: u64, mut dest: &mut [u8]) -> Result<()> {
        ensure!(
            offset <= self.size && dest.len() as u64 <= self.size - offset,
            "Invalid PDF range."
        );
        while !dest.is_empty() {
            let start = offset / BLOCK as u64 * BLOCK as u64;
            if let Some(i) = self.blocks.iter().position(|(at, _)| *at == start) {
                if i != 0 {
                    let block = self.blocks.remove(i).unwrap();
                    self.blocks.push_front(block);
                }
            } else {
                let block = self.fetch(start).await?;
                self.blocks.truncate(CACHE_BLOCKS - 1);
                self.blocks.push_front((start, block));
            }
            let bytes = &self.blocks[0].1[(offset - start) as usize..];
            let n = dest.len().min(bytes.len());
            dest[..n].copy_from_slice(&bytes[..n]);
            offset += n as u64;
            dest = &mut dest[n..];
        }
        Ok(())
    }
}
