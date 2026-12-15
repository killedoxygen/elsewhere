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
        let mut canceled = Vec::new();
        let group = if action == Batch::Resume {
            Group::Paused
        } else {
            Group::Active
        };
        for i in self.jobs.group(group).iter().collect::<Vec<_>>() {
            let mut job = self.jobs.edit(i).unwrap();
            if action == Batch::Resume {
                missing.extend(job.prepare_retry(&self.pool, &self.attempts));
                continue;
            }
            let cancel = action == Batch::Cancel
                || (action == Batch::Close && (self.book.private || job.edit.is_some()));
            if !cancel {
                job.pause();
            } else if matches!(job.status, Status::Running) {
                job.progress.cancel.store(true, Relaxed);
            } else {
                job.status = Status::Canceled;
                canceled.push(i);
            }
        }
        for index in canceled {
            self.uploaded_edit(index);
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
