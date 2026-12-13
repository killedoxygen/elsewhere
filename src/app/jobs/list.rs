//! Keep the scheduler and the virtual list on the same live index.
//! Positions are stable until a row is deleted. Worker events carry the ID too.
use super::{Job, Status};
use crate::rows::Rows;
use std::{
    collections::{BTreeSet, HashMap},
    ops::{Deref, DerefMut},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Review,
    Failed,
    Active,
    Paused,
    Finished,
}

impl Group {
    pub const ORDER: [Self; 5] = [
        Self::Review,
        Self::Failed,
        Self::Active,
        Self::Paused,
        Self::Finished,
    ];

    fn of(status: &Status) -> Self {
        match status {
            Status::Conflict(_) => Self::Review,
            Status::Failed(_) => Self::Failed,
            Status::Waiting | Status::Running => Self::Active,
            Status::Paused => Self::Paused,
            Status::Done | Status::Canceled => Self::Finished,
        }
    }
}

#[derive(Default)]
pub struct Jobs {
    items: Vec<Job>,
    index: Index,
}

#[derive(Default)]
struct Index {
    groups: [Rows; Group::ORDER.len()],
    positions: HashMap<u64, usize>,
    retained: Rows,
    running: BTreeSet<usize>,
    destinations: HashMap<(bool, String), usize>,
}

impl Index {
    fn track(&mut self, i: usize, job: &Job, add: bool) {
        self.groups[Group::of(&job.status) as usize].set(i, add);
        self.retained
            .set(i, add && job.edit.is_none() && job.retained());
        if add {
            self.positions.insert(job.task.id, i);
        } else {
            self.positions.remove(&job.task.id);
        }
        if matches!(job.status, Status::Running) {
            if add {
                self.running.insert(i);
            } else {
                self.running.remove(&i);
            }
        }
        if matches!(job.status, Status::Done) {
            let key = (job.task.upload(), job.target().to_owned());
            if add {
                *self.destinations.entry(key).or_default() += 1;
            } else if let Some(count) = self.destinations.get_mut(&key) {
                *count -= 1;
                if *count == 0 {
                    self.destinations.remove(&key);
                }
            }
        }
    }
}

impl Deref for Jobs {
    type Target = [Job];
    fn deref(&self) -> &[Job] {
        &self.items
    }
}
impl From<Vec<Job>> for Jobs {
    fn from(items: Vec<Job>) -> Self {
        let mut jobs = Self {
            items,
            ..Default::default()
        };
        jobs.rebuild();
        jobs
    }
}

impl Jobs {
    /// Keep the latest 200 ordinary transfers and all recoverable jobs.
    /// Completed history outside that window never needs rescanning.
    pub(in crate::app) fn snapshot(&self) -> Vec<Job> {
        let start = self
            .items
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, job)| job.edit.is_none())
            .nth(199)
            .map_or(0, |(i, _)| i);
        self.index
            .retained
            .iter()
            .take_while(|&i| i < start)
            .map(|i| &self.items[i])
            .chain(self.items[start..].iter().filter(|j| j.edit.is_none()))
            .map(|job| {
                let mut saved = job.clone();
                if matches!(job.status, Status::Running) {
                    saved.checkpoint();
                }
                saved
            })
            .collect()
    }
    pub fn group(&self, group: Group) -> &Rows {
        &self.index.groups[group as usize]
    }
    pub fn running(&self) -> impl ExactSizeIterator<Item = usize> + '_ {
        self.index.running.iter().copied()
    }
    pub fn badge(&self) -> usize {
        [Group::Active, Group::Review, Group::Failed]
            .into_iter()
            .map(|g| self.group(g).len())
            .sum()
    }
    pub fn destination(&self) -> Option<(bool, &str)> {
        let map = &self.index.destinations;
        if map.len() != 1 {
            return None;
        }
        map.keys().next().map(|(up, host)| (*up, host.as_str()))
    }
    pub fn find(&self, id: u64) -> Option<(usize, &Job)> {
        let i = *self.index.positions.get(&id)?;
        Some((i, &self.items[i]))
    }
    pub(in crate::app) fn edit(&mut self, i: usize) -> Option<Edit<'_>> {
        let job = self.items.get_mut(i)?;
        self.index.track(i, job, false);
        Some(Edit {
            job,
            index: &mut self.index,
            i,
        })
    }
    pub(in crate::app) fn push(&mut self, job: Job) {
        self.index.track(self.items.len(), &job, true);
        self.items.push(job);
    }
    pub(in crate::app) fn extend(&mut self, jobs: impl Iterator<Item = Job>) {
        self.items.reserve(jobs.size_hint().0);
        for job in jobs {
            self.push(job);
        }
    }
    pub(in crate::app) fn remove(&mut self, i: usize) {
        self.items.remove(i);
        self.rebuild();
    }
    pub fn retain(&mut self, keep: impl FnMut(&Job) -> bool) {
        let n = self.items.len();
        self.items.retain(keep);
        if n != self.items.len() {
            self.rebuild();
        }
    }
    fn rebuild(&mut self) {
        self.index = Index::default();
        for (i, job) in self.items.iter().enumerate() {
            self.index.track(i, job, true);
        }
    }
}

/// Reindex even if a transition returns early or assigns a new transfer ID.
pub(in crate::app) struct Edit<'a> {
    job: &'a mut Job,
    index: &'a mut Index,
    i: usize,
}
impl Deref for Edit<'_> {
    type Target = Job;
    fn deref(&self) -> &Job {
        self.job
    }
}
impl DerefMut for Edit<'_> {
    fn deref_mut(&mut self) -> &mut Job {
        self.job
    }
}
impl Drop for Edit<'_> {
    fn drop(&mut self) {
        self.index.track(self.i, self.job, true);
    }
}
