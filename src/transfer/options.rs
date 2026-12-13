//! Shared pacing for concurrent files. Charge payload bytes, never bytes
//! reused by a verified resume. A paused queue must release its turn promptly.
use super::{Progress, Relaxed};
use anyhow::Result;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;

pub struct Bandwidth {
    per_second: u64,
    next: Mutex<Instant>,
}

impl Bandwidth {
    pub fn new(kib: u64) -> Option<Arc<Self>> {
        (kib > 0).then(|| {
            Arc::new(Self {
                per_second: kib.saturating_mul(1024),
                next: Mutex::new(Instant::now()),
            })
        })
    }
    async fn spend(&self, bytes: u64, progress: &Progress) -> Result<()> {
        let mut clock = self.next.lock().await;
        let start = Instant::now().max(*clock);
        let duration = Duration::from_secs_f64(bytes as f64 / self.per_second as f64);
        let due = start + duration;
        *clock = due;
        drop(clock);
        while let Some(left) = due.checked_duration_since(Instant::now()) {
            progress.check()?;
            tokio::time::sleep(left.min(Duration::from_millis(100))).await;
        }
        Ok(())
    }
}

impl Progress {
    pub fn configure(&self, verify: bool, limit: Option<Arc<Bandwidth>>) {
        self.verify.store(verify, Relaxed);
        if let Some(b) = limit {
            let _ = self.bandwidth.set(b);
        }
    }
    pub(crate) fn buffer_size(&self, max: usize) -> usize {
        self.bandwidth
            .get()
            .map_or(max, |b| max.min((b.per_second / 10).max(1) as usize))
    }
    pub(crate) async fn before_write(&self, n: u64) -> Result<()> {
        if let Some(b) = self.bandwidth.get() {
            b.spend(n, self).await?;
        }
        self.check()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn two_jobs_share_one_budget() -> Result<()> {
        let limiter = Bandwidth::new(10);
        let a = Progress::default();
        let b = Progress::default();
        a.configure(false, limiter.clone());
        b.configure(false, limiter);
        assert_eq!(a.buffer_size(65536), 1024);
        let start = Instant::now();
        tokio::try_join!(a.before_write(1024), b.before_write(1024))?;
        assert!(start.elapsed() >= Duration::from_millis(190));
        Ok(())
    }
}
