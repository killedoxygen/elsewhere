use super::*;
impl App {
    pub(in crate::app) fn lost(&mut self, host: String, session: std::sync::Weak<Remote>) {
        if !self
            .pool
            .get(&host)
            .is_some_and(|s| session.ptr_eq(&Arc::downgrade(s)))
        {
            return;
        }
        self.pool.remove(&host);
        if self.target == host {
            self.connection = None;
            self.remote.generation += 1;
            self.view.address = host.clone();
            self.view.connection_error = Some("Connection interrupted. Reconnecting…".into());
        }
        self.schedule_retry(host);
    }
    pub(super) fn schedule_retry(&mut self, host: String) {
        let tries = self.retries.get(&host).map_or(0, |r| r.tries + 1);
        if tries >= 4 {
            self.retries.remove(&host);
            self.pause_waiting(&host);
            self.notice(format!(
                "Couldn’t reconnect to {host}. Resume when you’re back online."
            ));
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
        self.send.0.request_repaint_after(delay);
    }
    pub(in crate::app) fn retry_due(&mut self) {
        if self.connecting() {
            return;
        }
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
            self.send
                .0
                .request_repaint_after(when.saturating_duration_since(Instant::now()));
            return;
        }
        self.reopen(&host, host == self.target && self.connection.is_none());
    }
    pub(in crate::app) fn reopen(&mut self, host: &str, focus: bool) {
        let request = self.visited.get(host).map_or_else(
            || Request {
                host: host.to_string(),
                ..Default::default()
            },
            |p| p.route(self.linked.is_some()),
        );
        self.open_request(request, focus);
    }
}
