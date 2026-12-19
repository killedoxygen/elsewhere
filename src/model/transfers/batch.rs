//! One decision applied to everything it can apply to.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Batch {
    Pause,
    Resume,
    Cancel,
    Close,
}

impl Model {
    /// Transition all affected jobs before scheduling again or saving history.
    pub fn batch(&mut self, action: Batch) {
        let mut missing = BTreeSet::new();
        let group = if action == Batch::Resume {
            Group::Paused
        } else {
            Group::Active
        };
        for i in self.jobs.group(group).iter().collect::<Vec<_>>() {
            if action == Batch::Cancel
                || (action == Batch::Close && (self.book.private || self.jobs[i].edit.is_some()))
            {
                self.cancel_job(i);
            } else {
                let mut job = self.jobs.edit(i).unwrap();
                if action == Batch::Resume {
                    missing.extend(job.prepare_retry(&self.pool, &self.attempts));
                } else {
                    job.pause();
                }
            }
        }
        for host in missing {
            self.reopen(&host);
        }
        if action == Batch::Resume {
            self.start_next();
        }
        self.save_jobs();
        let _ = self.send.wake.try_send(());
    }
}
