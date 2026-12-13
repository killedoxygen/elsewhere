//! A host that stops answering is tried again a few times before the user is asked to.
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
        let showing: Vec<TabId> = self.folders.on_host(&host).map(|tab| tab.id).collect();
        for id in showing {
            if let Some(tab) = self.folders.tab_mut(id) {
                // Whatever was being read from it will never arrive.
                tab.folder.generation += 1;
                tab.folder.loading = false;
                tab.ask.error = None;
            }
        }
        self.schedule_retry(host);
    }

    pub(in crate::model) fn schedule_retry(&mut self, host: String) {
        let tries = self.retries.get(&host).map_or(0, |r| r.tries + 1);
        if tries >= 4 {
            self.retries.remove(&host);
            self.pause_waiting(&host);
            let message = format!("Couldn’t reconnect to {host}. Resume when you’re back online.");
            let mut shown = false;
            for tab in self.folders.iter_mut().filter(|t| t.host() == Some(&host)) {
                tab.ask.error = Some(message.clone());
                shown = true;
            }
            if !shown {
                self.notice(message);
            }
            return;
        }
        let delay = Duration::from_secs(1 << tries);
        self.retries.insert(
            host,
            Retry {
                tries,
                next: Instant::now() + delay,
            },
        );
        self.wake_after(delay);
    }

    /// Whether a lost host is still being tried without being asked.
    pub fn retrying(&self, host: &str) -> bool {
        self.retries.contains_key(host) || self.attempts.contains_key(host)
    }

    pub(in crate::model) fn retry_due(&mut self) {
        let Some((host, when)) = self
            .retries
            .iter()
            .filter(|(h, _)| !self.attempts.contains_key(*h))
            .map(|(h, r)| (h.clone(), r.next))
            .min_by_key(|(_, t)| *t)
        else {
            return;
        };
        if when > Instant::now() {
            return;
        }
        self.reopen(&host);
    }

    /// Open a host's session again for whatever is waiting on it.
    pub(in crate::model) fn reopen(&mut self, host: &str) {
        if self.attempts.contains_key(host) {
            return;
        }
        self.open_request(
            Request {
                host: host.to_string(),
                ..Default::default()
            },
            None,
        );
    }
}
