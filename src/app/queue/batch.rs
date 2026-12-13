use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Batch {
    Pause,
    Resume,
    Cancel,
    Close,
}

impl App {
    /// Transition all affected jobs before scheduling again or saving history.
    pub fn batch(&mut self, action: Batch) {
        let mut missing = BTreeSet::new();
        let mut canceled = Vec::new();
        for (i, job) in self.jobs.iter_mut().enumerate() {
            if action == Batch::Resume {
                if matches!(job.status, Status::Paused) {
                    job.reset();
                    for host in job.task.hosts() {
                        if !self.pool.contains_key(host) && !self.attempts.contains_key(host) {
                            missing.insert(host.to_owned());
                        }
                    }
                }
                continue;
            }
            if !job.pending() {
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
            self.reopen(&host, self.connection.is_none() && !self.connecting());
        }
        if action == Batch::Resume {
            self.start_next();
        }
        self.save_jobs();
        self.send.0.request_repaint();
    }
}
