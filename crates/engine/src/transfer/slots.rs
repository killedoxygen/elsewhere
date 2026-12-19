//! Limit open data handles independently of metadata and publication.
use super::{Engine, Node, PARALLEL_FILES, Policy, Pool, Progress, Stamp, Transfer};
use crate::remote::{
    Remote,
    channels::{BLOCK, Channels, Lane},
};
use anyhow::Result;
use explorer::{Entry, Kind};
use tokio::sync::{Semaphore, SemaphorePermit};

pub(super) enum Slot<'a> {
    Primary { _permit: SemaphorePermit<'a> },
    Auxiliary(Lane<'a>),
}

fn fits_batch(size: u64) -> bool {
    (1..=BLOCK as u64).contains(&size)
}

impl Transfer {
    // A transfer can touch two hosts. Always take permits in the pool's
    // sorted order so opposite directions cannot deadlock each other.
    pub(super) async fn reserve<'a>(
        &self,
        pool: &'a Pool,
        budget: impl Fn(&'a Remote) -> &'a Semaphore,
    ) -> Result<Vec<SemaphorePermit<'a>>> {
        let mut permits = Vec::with_capacity(pool.len().min(2));
        for (host, session) in pool {
            if self.hosts().any(|name| name == host) {
                permits.push(budget(session).acquire().await?);
            }
        }
        Ok(permits)
    }

    fn fresh_copy(&self) -> bool {
        self.policy == Policy::Ask
            && !self.resume
            && !self
                .guard
                .as_ref()
                .is_some_and(super::Guard::needs_readback)
    }

    fn allows_auxiliary(&self, progress: &Progress) -> bool {
        self.fresh_copy() && progress.bandwidth.get().is_none()
    }

    pub(super) fn same_server<'a>(
        &self,
        pool: &'a Pool,
        progress: &Progress,
    ) -> Option<(&'a Channels, std::time::Duration)> {
        let host = self.from.host()?;
        if self.to.host() != Some(host) || !self.allows_auxiliary(progress) {
            return None;
        }
        let server = pool.get(host)?;
        Some((server.channels.as_ref()?, server.latency()))
    }

    // On short links, a single subsystem can serialize a whole batch of
    // fsyncs before spare channels open. Only prepare them for directories
    // with more eligible uploads than the primary slots can hold.
    pub(super) async fn prepare_batch(&self, pool: &Pool, progress: &Progress, entries: &[Entry]) {
        let (Node::Local(_), Node::Remote(host, _)) = (&self.from, &self.to) else {
            return;
        };
        if entries.len() <= PARALLEL_FILES || !self.allows_auxiliary(progress) {
            return;
        }
        let mut files = entries
            .iter()
            .filter(|e| e.kind == Kind::File && fits_batch(e.size));
        if let Some(server) = pool.get(host)
            && server.latency().as_millis() < 10
            && let Some(channels) = &server.channels
            && channels.cold()
            && files.nth(PARALLEL_FILES).is_some()
        {
            channels.negotiate(server.latency()).await;
        }
    }

    pub(super) async fn copy(
        &self,
        engine: &Engine,
        progress: &Progress,
        source: Stamp,
    ) -> Result<()> {
        let _file = progress.admit_file().await?;
        let _large = if source.size > BLOCK as u64 {
            self.reserve(&engine.pool, |s| &s.large_files).await?
        } else {
            Vec::new()
        };
        progress.check()?;
        let pool = &engine.pool;
        let server = self.same_server(pool, progress).filter(|_| source.size > 0);
        let host = match (&self.from, &self.to) {
            (Node::Local(_), Node::Remote(host, _)) | (Node::Remote(host, _), Node::Local(_)) => {
                pool.get(host)
            }
            _ => None,
        };
        // One block per file bounds memory. The primary stream handles
        // throttling, empty virtual files, guarded replacements and resumes.
        let batch = host
            .filter(|_| self.allows_auxiliary(progress) && fits_batch(source.size))
            .and_then(|s| s.channels.as_ref().map(|channels| (channels, s.latency())));
        let acquire = async {
            if let Some((channels, latency)) = server {
                if channels.cold() {
                    channels.negotiate(latency).await;
                }
                if let Some(lane) = channels.copy_lane() {
                    return Ok(Slot::Auxiliary(lane));
                }
            }
            if let Some((channels, latency)) = batch {
                if channels.cold() && engine.slots.available_permits() == 0 {
                    tokio::select! {
                        slot = engine.slots.acquire() => return Ok(Slot::Primary { _permit:slot? }),
                        _ = channels.negotiate(latency) => {}
                    }
                }
                let lane = if self.upload() {
                    channels.lane()
                } else {
                    channels.read_lane()
                };
                if let Some(lane) = lane {
                    return Ok(Slot::Auxiliary(lane));
                }
            }
            Ok::<_, anyhow::Error>(Slot::Primary {
                _permit: engine.slots.acquire().await?,
            })
        };
        // Only prefetch a lookup when an existing name stops the copy.
        let lookup = (server.is_some()
            || (self.fresh_copy() && engine.slots.available_permits() == 0))
            .then(|| {
                self.to
                    .host()
                    .and_then(|h| pool.get(h))
                    .filter(|s| s.storage().is_none() && !s.latency().is_zero())
                    .and_then(|s| s.folder_lookups.try_acquire().ok())
            })
            .flatten();
        let copy = async {
            let (slot, existing) = if let Some(lookup) = lookup {
                let ready = tokio::try_join!(acquire, self.to.stamp(pool))?;
                drop(lookup);
                ready
            } else {
                (acquire.await?, self.to.stamp(pool).await?)
            };
            self.copy_with_slot(pool, progress, source, slot, existing)
                .await
        };
        tokio::pin!(copy);
        tokio::select! {
            biased;
            result = &mut copy => result,
            _ = self.to.preflight(pool, progress), if !self.resume => copy.await,
        }
    }
}

impl Slot<'_> {
    pub fn lane(&self) -> Option<&Lane<'_>> {
        match self {
            Self::Auxiliary(lane) => Some(lane),
            Self::Primary { .. } => None,
        }
    }
}
