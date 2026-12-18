//! Keep one retry schedule per lost session, shared by its tabs and transfers.
use super::*;

impl Model {
    pub(in crate::model) fn lost(&mut self, host: String, session: std::sync::Weak<Remote>) {
        if !self
            .pool
            .get(&host)
            .is_some_and(|s| session.ptr_eq(&Arc::downgrade(s)))
        {
            return;
        }
        self.pool.remove(&host);
        for tab in self.folders.iter_mut().filter(|t| t.host() == Some(&host)) {
            // Whatever was being read from it will never arrive.
            tab.folder.generation += 1;
            tab.folder.loading = false;
            tab.ask.error = None;
        }
        self.schedule_retry(host);
    }

    pub(super) fn schedule_retry(&mut self, host: String) {
        let delay = self.retries.get(&host).map_or(Duration::from_secs(1), |r| {
            (r.delay * 2).min(Duration::from_secs(30))
        });
        let since = Instant::now();
        self.retries.insert(host, Retry { since, delay });
        self.wake_after(delay);
    }

    pub fn retrying(&self, host: &str) -> bool {
        self.retries.contains_key(host)
    }

    pub fn connecting_to(&self, host: &str) -> bool {
        self.attempts.contains_key(host)
    }

    /// One wake can cover several hosts. On activation shorten long waits.
    pub fn retry_due(&mut self, activated: bool) {
        let mut due = Vec::new();
        for (host, retry) in &self.retries {
            let elapsed = retry.since.elapsed();
            let ready = elapsed >= retry.delay || (activated && elapsed >= Duration::from_secs(5));
            if ready && !self.connecting_to(host) {
                due.push(host.clone());
            }
        }
        for host in due {
            self.reopen(&host);
        }
    }

    pub(in crate::model) fn reopen(&mut self, host: &str) {
        if !self.needs_session(host) {
            self.retries.remove(host);
        } else {
            self.open_request(Request::new(host, None), None);
        }
    }
}
