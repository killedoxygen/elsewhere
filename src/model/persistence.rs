//! Own the jobs started by this window. Merge only changes this window made,
//! including removals, while holding the cross-process transaction lock.
use super::{Book, Job, store, tabs::Tabs, transfers};
use anyhow::{Context, Result};
use std::{collections::HashSet, fs::File, path::PathBuf};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Snapshot {
    pub book: Option<Book>,
    pub jobs: Option<Vec<Job>>,
    pub clear: bool,
    pub tabs: Option<Tabs>,
    pub forget_tabs: bool,
}

struct Session {
    dir: PathBuf,
    _lease: File,
    first: bool,
    owned: HashSet<u64>,
    previous: Book,
}

pub(super) fn open(
    restore: &mut Option<Tabs>,
    report: impl Fn(String) + Send + 'static,
) -> (Book, Vec<Job>, Option<store::Writer<Snapshot>>) {
    let dir = dirs::config_dir()
        .context("Missing settings directory")
        .map(|dir| dir.join("elsewhere"));
    match dir.and_then(Session::open) {
        Ok((mut state, list)) => {
            let book = state.previous.clone();
            if state.first && !book.private {
                match store::read(&state.dir.join("tabs.json")) {
                    Ok(tabs) => *restore = tabs,
                    Err(e) => report(format!("Couldn’t reopen folders. {e:#}")),
                }
            }
            let writer = store::Writer::new(move |snapshot| {
                if let Err(err) = state.save(snapshot) {
                    report(format!("Couldn’t save activity. {err:#}"));
                }
            });
            (book, list, Some(writer))
        }
        Err(err) => {
            report(format!("Activity won’t be saved this session. {err:#}"));
            (
                Book {
                    private: true,
                    ..Default::default()
                },
                vec![],
                None,
            )
        }
    }
}

impl Session {
    fn open(dir: PathBuf) -> Result<(Self, Vec<Job>)> {
        let _lock = store::lock(&dir)?;
        let (lease, first) = store::join(&dir)?;
        let previous: Book = store::read(&dir.join("places.json"))?;
        let mut list: Vec<Job> = if first && !previous.private {
            store::read(&dir.join("transfers.json"))?
        } else {
            vec![]
        };
        transfers::restore(&mut list);
        let owned = list.iter().map(|j| j.task.id).collect();
        Ok((
            Self {
                dir,
                _lease: lease,
                first,
                owned,
                previous,
            },
            list,
        ))
    }

    fn save(&mut self, snapshot: Snapshot) -> Result<()> {
        if snapshot.jobs.is_none()
            && snapshot.book.is_none()
            && snapshot.tabs.is_none()
            && !snapshot.forget_tabs
            && !snapshot.clear
        {
            return Ok(());
        }
        let _lock = store::lock(&self.dir)?;
        let places = self.dir.join("places.json");
        let transfers = self.dir.join("transfers.json");
        let mut book: Book = store::read(&places)?;
        if let Some(next) = snapshot.book {
            book.merge(&self.previous, &next, snapshot.clear);
            store::write(&places, &book)?;
            self.previous = next;
        }
        let tabs = self.dir.join("tabs.json");
        if book.private || snapshot.clear || snapshot.forget_tabs {
            if tabs.exists() {
                std::fs::remove_file(tabs)?;
            }
        } else if self.first
            && let Some(saved) = snapshot.tabs
        {
            store::write(&tabs, &saved)?;
        }
        if book.private {
            if transfers.exists() {
                store::write(&transfers, &Vec::<Job>::new())?;
            }
            if let Some(jobs) = snapshot.jobs {
                self.owned.extend(jobs.iter().map(|j| j.task.id));
            }
        } else if let Some(mut jobs) = snapshot.jobs {
            let mut list: Vec<Job> = store::read(&transfers)?;
            let owned = jobs.iter().map(|j| j.task.id).collect();
            // Never put completed rows back after another window cleared them.
            let existing: HashSet<_> = list.iter().map(|j| j.task.id).collect();
            jobs.retain(|j| {
                j.retained() || !self.owned.contains(&j.task.id) || existing.contains(&j.task.id)
            });
            list.retain(|job| {
                !self.owned.contains(&job.task.id) && (!snapshot.clear || job.retained())
            });
            list.extend(jobs);
            list.sort_by_key(|j| j.created);
            let mut completed = 0;
            list.reverse();
            list.retain(|job| {
                if job.retained() {
                    return true;
                }
                completed += 1;
                completed <= 200
            });
            list.reverse();
            store::write(&transfers, &list)?;
            self.owned = owned;
        }
        Ok(())
    }
}
