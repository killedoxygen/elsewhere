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
                job.reset();
                for host in job.task.hosts() {
                    if !self.pool.contains_key(host) && !self.attempts.contains_key(host) {
                        missing.insert(host.to_owned());
                    }
                }
                continue;
            }
            let cancel = action == Batch::Cancel
                || (action == Batch::Close && (self.book.private || job.edit.is_some()));
            match (cancel, &job.status) {
                (true, Status::Running) => job.progress.cancel.store(true, Relaxed),
                (false, Status::Running) => job.progress.pause.store(true, Relaxed),
                (true, _) => {
                    job.status = Status::Canceled;
                    canceled.push(i);
                }
                _ => job.status = Status::Paused,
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
