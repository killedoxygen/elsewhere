//! Requests finish in any order. Only the contiguous prefix is released to
//! the reader or counted in the resume checkpoint.
use super::{
    BLOCK,
    request::{self, Pending},
    window::{BUDGET, Path},
};
use crate::remote::channels::{File, Handles, WAVE};
use futures_util::{StreamExt, stream::FuturesUnordered};
use std::{
    collections::VecDeque,
    io,
    sync::Arc,
    time::{Duration, Instant},
};

// An independent SSH session has a smaller window than the group of
// subsystems sharing the control connection.
const WORKER_WINDOW: usize = 2 * 1024 * 1024 / BLOCK;
const MAX_RETRIES_IN_FLIGHT: usize = 3;

struct Block {
    offset: u64,
    length: usize,
    path: usize,
    issued: Instant,
    alternate: Option<usize>,
    data: Option<Vec<u8>>,
}

pub struct Queue {
    handles: Handles,
    paths: Vec<Path>,
    cursor: usize,
    blocks: VecDeque<Block>,
    requests: FuturesUnordered<Pending>,
    reading: bool,
    waiting: usize,
    end: u64,
}

impl Queue {
    pub fn new(handles: Handles, reading: bool, end: u64) -> Self {
        let initial = if handles.expanded() {
            2
        } else if reading {
            handles.shared.len()
        } else {
            12
        };
        let primary = Path::new(handles.latency, initial);
        Self {
            handles,
            paths: vec![primary],
            cursor: 0,
            blocks: VecDeque::new(),
            requests: FuturesUnordered::new(),
            reading,
            waiting: 0,
            end,
        }
    }

    pub fn busy(&self) -> bool {
        !self.blocks.is_empty()
    }

    pub fn pop(&mut self) -> Option<(Vec<u8>, usize)> {
        let block = self.blocks.front_mut()?;
        let data = block.data.take()?;
        let length = block.length;
        self.blocks.pop_front();
        Some((data, length))
    }

    fn add_paths(&mut self) -> bool {
        let count = self.handles.collect_ready();
        for _ in 0..count {
            self.paths.push(Path::new(self.handles.latency, 2));
        }
        count > 0
    }

    pub fn available(&mut self) -> Option<usize> {
        self.add_paths();
        if self.blocks.len() >= BUDGET || self.requests.len() >= BUDGET {
            return None;
        }
        self.best(None)
    }

    fn best(&self, exclude: Option<usize>) -> Option<usize> {
        let now = Instant::now();
        let multiple = self.paths.iter().skip(1).any(|p| p.limit > 0);
        self.paths
            .iter()
            .enumerate()
            .filter(|(i, _)| Some(*i) != exclude)
            .filter_map(|(i, p)| {
                // Leave the control connection responsive to folder requests.
                let cap = if !multiple {
                    BUDGET
                } else if i == 0 {
                    2
                } else {
                    WORKER_WINDOW
                };
                Some((p.load(cap, now)?, i))
            })
            .min()
            .map(|(_, i)| i)
    }

    fn file(&mut self, path: usize) -> Arc<File> {
        self.paths[path].queued(Instant::now());
        if path == 0 {
            let file = &self.handles.shared[self.cursor % self.handles.shared.len()];
            self.cursor = self.cursor.wrapping_add(1);
            file.clone()
        } else {
            self.handles.independent[path - 1].clone()
        }
    }

    pub fn push(
        &mut self,
        path: usize,
        offset: u64,
        length: usize,
        bytes: Option<&[u8]>,
    ) -> io::Result<()> {
        self.blocks.push_back(Block {
            offset,
            length,
            path,
            issued: Instant::now(),
            alternate: None,
            data: None,
        });
        let file = self.file(path);
        let request = match bytes {
            None => request::read(file, path, offset, length),
            Some(bytes) => request::write(&file, path, offset, bytes).inspect_err(|error| {
                if Handles::transport_error(error) {
                    self.handles.interrupted();
                }
            })?,
        };
        self.requests.push(request);
        self.waiting += 1;
        Ok(())
    }

    // Only reads can race a late original. A duplicate write might still
    // be in flight when the staged file is published.
    fn rescue(&mut self) {
        if !self.reading || self.paths.len() < 2 {
            return;
        }
        let delay = (self.handles.latency * 4).max(Duration::from_millis(300));
        for index in 0..self.blocks.len() {
            let block = &self.blocks[index];
            if block.data.is_some() || block.alternate.is_some() {
                continue;
            }
            let old = &self.paths[block.path];
            // Count both copies until one actually finishes. Unbounded
            // speculation competes with the original on lossy links.
            if old.limit != 0 && self.requests.len() >= self.waiting + MAX_RETRIES_IN_FLIGHT {
                continue;
            }
            if !old.delayed(block.issued.elapsed(), delay) {
                continue;
            }
            let Some(other) = self.best(Some(block.path)) else {
                continue;
            };
            if old.limit != 0 && !self.paths[other].can_retry(delay / 2) {
                continue;
            }
            let (offset, length) = (block.offset, block.length);
            self.blocks[index].alternate = Some(other);
            let file = self.file(other);
            self.requests
                .push(request::read(file, other, offset, length));
        }
    }

    // A queued request waiting several round trips signals congestion.
    // Avoid extra logins while the first connection is delivering promptly.
    fn observe(&self) {
        let Some(first) = self.blocks.front() else {
            return;
        };
        if first.data.is_some() || !self.paths[first.path].pressured(first.issued.elapsed()) {
            return;
        }
        if self.paths.len() == 1 {
            self.handles.expand(WAVE);
        } else if self.paths.len() > WAVE && self.end - first.offset > 4 * 1024 * 1024 {
            self.handles.expand(2 * WAVE);
        }
    }

    pub async fn receive(&mut self) -> io::Result<()> {
        let tick = self
            .handles
            .latency
            .clamp(Duration::from_millis(40), Duration::from_millis(100));
        let reply = loop {
            tokio::select! {
                reply = self.requests.next() => break reply.ok_or_else(||io::Error::other("No active SFTP requests"))?,
                _ = tokio::time::sleep(tick) => {
                    self.observe();
                    let arrived = self.add_paths();
                    self.rescue();
                    if arrived {
                        return Ok(());
                    }
                }
            }
        };
        self.observe();
        self.paths[reply.path].delivered(Instant::now());
        let Some(first) = self.blocks.front() else {
            return Ok(());
        };
        let Some(delta) = reply.offset.checked_sub(first.offset) else {
            return Ok(());
        };
        let block = &mut self.blocks[delta as usize / BLOCK];
        if block.data.is_some() {
            return Ok(());
        }
        match reply.result {
            Ok(bytes) => {
                self.waiting -= 1;
                block.data = Some(bytes);
            }
            Err(error) if Handles::transport_error(&error) => {
                if reply.path > 0 {
                    self.handles.independent[reply.path - 1].retire();
                    self.paths[reply.path].limit = 0;
                }
                if !self.reading || reply.path == 0 {
                    self.handles.interrupted();
                    return Err(error.into());
                }
                // Keep the other request alive if this read was racing a retry.
                if let Some(other) = block.alternate.take()
                    && reply.path == block.path
                {
                    block.path = other;
                }
            }
            Err(error) => return Err(error.into()),
        }
        self.rescue();
        Ok(())
    }

    pub async fn close(self) -> anyhow::Result<()> {
        drop(self.requests);
        self.handles.close().await
    }
}
