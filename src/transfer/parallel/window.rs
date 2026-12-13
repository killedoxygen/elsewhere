//! A path is one TCP congestion window, even when it carries many handles.
use super::BLOCK;
use std::time::{Duration, Instant};

pub const BUDGET: usize = 16 * 1024 * 1024 / BLOCK;
const PROBE_WINDOW: usize = 4 * 1024 * 1024 / BLOCK;

pub struct Path {
    pending: usize,
    last: Instant,
    previous: Instant,
    pub limit: usize,
    completed: usize,
    target: Duration,
    start: Instant,
    sample: usize,
}

impl Path {
    pub fn new(rtt: Duration, initial: usize) -> Self {
        let now = Instant::now();
        Self {
            pending: 0,
            last: now,
            previous: now,
            limit: initial,
            completed: 0,
            target: (rtt * 3).clamp(Duration::from_millis(150), Duration::from_secs(2)),
            start: now,
            sample: 0,
        }
    }

    pub fn queued(&mut self, now: Instant) {
        if self.pending == 0 {
            self.last = now;
            self.start = now;
            self.sample = 0;
        }
        self.pending += 1;
    }

    pub fn delivered(&mut self, now: Instant) {
        self.pending -= 1;
        if self.limit == 0 {
            return;
        }
        let gap = now - self.last;
        self.previous = self.last;
        self.last = now;
        self.completed += 1;
        if self.completed == 1 && self.limit <= 8 {
            self.limit = if gap > self.target * 2 { 2 } else { 8 };
            return;
        }
        self.sample += 1;
        let elapsed = now - self.start;
        // A retransmission can bunch two late replies together. Keep
        // ranges available for other paths until delivery catches up.
        if self.limit == 8 && self.completed == 2 && gap < Duration::from_millis(8) {
            self.limit = if elapsed <= self.target / 2 {
                BUDGET
            } else {
                PROBE_WINDOW
            };
        } else if matches!(self.limit, 8 | PROBE_WINDOW)
            && self.sample == 8
            && elapsed <= self.target / 2
        {
            self.limit = BUDGET;
        } else if self.sample >= self.limit || elapsed >= self.target * 2 {
            let estimate =
                (self.target.as_nanos() * self.sample as u128).div_ceil(elapsed.as_nanos().max(1));
            self.limit = (estimate as usize).clamp(2, BUDGET.min(self.limit * 2));
        } else {
            return;
        }
        self.sample = 0;
        self.start = now;
    }

    // A deep queue on a narrow link is fine while replies keep arriving.
    // Allow extra time for the first two MiB during TCP slow start.
    pub fn pressured(&self, age: Duration) -> bool {
        if self.completed < 16 {
            return age > self.target * 2 && self.last.elapsed() > self.target;
        }
        // Sporadic replies can mask a stuck request after the measured
        // delivery rate has collapsed.
        if self.limit <= 8 && age > self.target * 2 {
            return true;
        }
        let grace = if self.limit == 2 {
            self.target / 2
        } else {
            self.target
        };
        age > self.target && self.last.elapsed() > grace
    }

    pub fn delayed(&self, age: Duration, delay: Duration) -> bool {
        self.limit == 0 || (age > delay && self.last.elapsed() > delay / 2)
    }

    // Let an idle worker take a delayed range even when the last original
    // read has already been issued. Require two recent replies on a busy
    // worker so one completion on a saturated link cannot start a retry.
    pub fn can_retry(&self, gap: Duration) -> bool {
        self.pending == 0 || (self.completed >= 2 && self.previous.elapsed() < gap)
    }

    pub fn load(&self, cap: usize, now: Instant) -> Option<usize> {
        let limit = self.limit.min(cap);
        if self.pending >= limit || (self.pending != 0 && now - self.last > self.target) {
            return None;
        }
        Some((self.pending + 1) * BUDGET / limit)
    }
}
