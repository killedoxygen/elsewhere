//! A window can lower the file limit during a folder copy. Let existing
//! writes finish, then admit new ones against the same budget on every lane.
use super::Progress;
use anyhow::Result;
use std::sync::{Arc, Mutex};
use tokio::{
    sync::Notify,
    time::{Duration, timeout},
};

#[derive(Default)]
struct State {
    limit: usize,
    active: usize,
}

#[derive(Default)]
pub struct FileLimit {
    state: Mutex<State>,
    changed: Notify,
}

pub(super) struct Permit<'a>(&'a FileLimit);

impl FileLimit {
    pub fn new(limit: usize) -> Arc<Self> {
        let this = Arc::new(Self::default());
        this.set(limit);
        this
    }

    pub fn set(&self, limit: usize) {
        self.state.lock().unwrap().limit = limit;
        self.changed.notify_waiters();
    }

    fn take(&self) -> Option<Permit<'_>> {
        let mut state = self.state.lock().unwrap();
        if state.limit > 0 && state.active >= state.limit {
            return None;
        }
        state.active += 1;
        Some(Permit(self))
    }
}

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        self.0.state.lock().unwrap().active -= 1;
        self.0.changed.notify_one();
    }
}

impl Progress {
    pub fn file_options(&self, limit: Arc<FileLimit>, preserve_modified: bool) {
        self.preserve_modified
            .store(preserve_modified, super::Relaxed);
        let _ = self.files.set(limit);
    }

    pub(super) async fn admit_file(&self) -> Result<Option<Permit<'_>>> {
        let Some(limit) = self.files.get() else {
            return Ok(None);
        };
        loop {
            self.check()?;
            let changed = limit.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            if let Some(permit) = limit.take() {
                return Ok(Some(permit));
            }
            // A paused or canceled file must not wait behind a stalled one.
            let _ = timeout(Duration::from_millis(100), changed).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn concurrent_jobs_share_one_adjustable_budget() -> Result<()> {
        let limit = FileLimit::new(1);
        let a = Progress::default();
        let b = Progress::default();
        a.file_options(limit.clone(), false);
        b.file_options(limit.clone(), false);
        let first = a.admit_file().await?;
        assert!(limit.take().is_none());
        limit.set(2);
        let second = b.admit_file().await?;
        limit.set(1);
        drop(first);
        assert!(limit.take().is_none());
        drop(second);
        assert!(limit.take().is_some());
        Ok(())
    }
}
