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

impl Model {
    /// Resolve exactly the displayed set. Schedule and persist once for the whole answer.
    pub fn answer_conflicts(&mut self, ids: Vec<u64>, choice: Answer) {
        let ids: HashSet<_> = ids.into_iter().collect();
        let indices: Vec<_> = ids
            .iter()
            .filter_map(|&id| self.jobs.find(id).map(|(i, _)| i))
            .collect();
        let Some(&first) = indices.first() else {
            return;
        };
        let folder = self.jobs[first].task.to.parent();
        if indices.len() != ids.len()
            || indices.iter().any(|&i| {
                let job = &self.jobs[i];
                !choice.applies(job, ids.len() > 1) || job.task.to.parent() != folder
            })
        {
            self.notice("Transfers changed. Review the remaining conflicts.");
            return;
        }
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
