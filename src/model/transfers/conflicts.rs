//! Answering transfers that found something already there.
use super::*;
use std::collections::HashSet;

/// A name for keeping an incoming file beside the one already there.
pub fn copy_name(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => format!("{stem} copy.{extension}"),
        _ => format!("{name} copy"),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Skip,
    KeepBoth,
    Merge,
    Replace,
}

impl Answer {
    pub fn applies(self, job: &Job, bulk: bool) -> bool {
        let Status::Conflict(info) = &job.status else {
            return false;
        };
        let matching = |kind| info.incoming.kind == kind && info.existing.kind == kind;
        match self {
            Self::Skip | Self::KeepBoth => true,
            Self::Merge => matching(Kind::Folder),
            // Edits and changed-after-review copies need a fresh individual decision.
            Self::Replace => {
                matching(Kind::File) && (!bulk || (job.edit.is_none() && job.task.guard.is_none()))
            }
        }
    }
}

impl Jobs {
    /// Resolve a review snapshot by ID. Every answer must land in the same folder.
    pub fn conflicts(&self, ids: &[u64]) -> Option<Vec<usize>> {
        let (_, first) = self.find(*ids.first()?)?;
        let folder = first.task.to.parent();
        ids.iter()
            .map(|&id| {
                let (i, job) = self.find(id)?;
                (job.task.to.parent() == folder).then_some(i)
            })
            .collect()
    }
}

impl Job {
    pub fn can_keep_both(&self, name: &str) -> bool {
        matches!(self.status, Status::Conflict(_))
            && name != self.task.to.name()
            && self.task.to.parent().child(name).is_ok()
    }
}

impl Model {
    /// Resolve exactly the displayed set. Schedule and persist once for the whole answer.
    pub fn answer_conflicts(&mut self, mut ids: Vec<u64>, choice: Answer) {
        let mut seen = HashSet::new();
        ids.retain(|id| seen.insert(*id));
        let Some(indices) = self.jobs.conflicts(&ids).filter(|indices| {
            indices
                .iter()
                .all(|&i| choice.applies(&self.jobs[i], ids.len() > 1))
        }) else {
            self.notice("Transfers changed. Review the remaining conflicts.");
            return;
        };
        for index in indices {
            match choice {
                Answer::Skip => self.cancel_job(index),
                Answer::KeepBoth => {
                    let name = copy_name(self.jobs[index].task.to.name());
                    self.answer(index, Policy::Ask, Some(name));
                }
                Answer::Replace => self.answer(index, Policy::Replace, None),
                Answer::Merge => self.answer(index, Policy::SkipExisting, None),
            }
        }
        self.start_next();
        self.save_jobs();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::transfer::{Conflict, Stamp};

    fn waiting(incoming: Kind, existing: Kind) -> Job {
        let stamp = |kind| Stamp {
            kind,
            size: 12,
            modified: None,
            mode: None,
        };
        let mut job = Job::new(Transfer::new(
            Node::Local("one".into()),
            Node::Local("two".into()),
            incoming,
        ));
        job.status = Status::Conflict(Conflict {
            current: None,
            existing: stamp(existing),
            incoming: stamp(incoming),
        });
        job
    }

    #[test]
    fn review_follows_jobs_when_history_is_cleared() {
        let mut jobs = Jobs::from(vec![
            waiting(Kind::File, Kind::File),
            waiting(Kind::File, Kind::File),
        ]);
        let ids = [jobs[0].task.id, jobs[1].task.id];
        assert_eq!(jobs.conflicts(&ids), Some(vec![0, 1]));
        jobs.retain(|job| job.task.id == ids[1]);
        assert!(jobs.conflicts(&ids).is_none());
        assert_eq!(jobs.conflicts(&ids[1..]), Some(vec![0]));
    }

    #[test]
    fn bulk_answers_cannot_replace_changes_that_need_individual_review() {
        let mut file = waiting(Kind::File, Kind::File);
        assert!(Answer::Replace.applies(&file, true));
        file.task.guard = Some(Default::default());
        assert!(!Answer::Replace.applies(&file, true));
        assert!(Answer::Replace.applies(&file, false));
        assert!(Answer::KeepBoth.applies(&file, true));

        let folder = waiting(Kind::Folder, Kind::Folder);
        assert!(Answer::Merge.applies(&folder, true));
        assert!(!Answer::Replace.applies(&folder, true));
        let mixed = waiting(Kind::Folder, Kind::File);
        assert!(!Answer::Merge.applies(&mixed, true));
        assert!(!Answer::Replace.applies(&mixed, true));
        assert!(Answer::KeepBoth.applies(&mixed, true));
        assert!(Answer::Skip.applies(&mixed, true));
    }
}
