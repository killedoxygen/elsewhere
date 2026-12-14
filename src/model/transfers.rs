//! The queue of what is crossing, and the decisions made about it.
mod batch;
mod conflicts;
mod job;
mod list;
mod scheduler;

pub use batch::Batch;
pub use conflicts::{Answer, copy_name};
pub(super) use job::restore;
pub use job::{Job, Status};
pub use list::{Group, Jobs};

use super::*;

impl Model {
    /// The selection of the folder in front on one side, as transfers name it.
    pub fn selection(&self, side: Side) -> Vec<(Node, Kind)> {
        let tab = self.folders.front(side);
        let host = tab.host().unwrap_or_default();
        let pane = &tab.folder;
        pane.selected
            .iter()
            .map(|row| {
                let at = pane.location(row);
                (Node::from_location(&at, host), pane.at(row).kind)
            })
            .collect()
    }

    /// Send the selection across the seam: to the folder in front there, and to any ticked
    /// behind it. In a tree, what was chosen inside a folder keeps its place under it.
    pub fn send(&mut self, side: Side) {
        let targets: Vec<Node> = self
            .folders
            .targets(side)
            .into_iter()
            .filter(|tab| self.stage(tab.id) == Stage::Open)
            .filter_map(|tab| tab.node())
            .collect();
        if targets.is_empty() {
            return;
        }
        let tab = self.folders.front(side);
        let Some(from) = tab.node() else { return };
        let mut tasks = Vec::new();
        for (relative, entry) in tab.folder.selected_paths() {
            for to in &targets {
                let made = (|| {
                    let source = from.descend(&relative)?;
                    let mut task = Transfer::new(source, to.descend(&relative)?, entry.kind);
                    if relative.contains('/') {
                        // The folders it sits in are made on the way.
                        task.under = Some(to.clone());
                    }
                    anyhow::Ok(task)
                })();
                match made {
                    Ok(task) => tasks.push(task),
                    Err(e) => return self.notice(e.to_string()),
                }
            }
        }
        self.add_tasks(tasks);
    }

    /// Copy items into each of these folders under their own names.
    pub fn send_to(&mut self, items: Vec<(Node, Kind)>, folders: &[Node]) {
        let list = items
            .iter()
            .flat_map(|(from, kind)| {
                folders.iter().map(move |to| {
                    let path = to.child(from.name())?;
                    Ok(Transfer::new(from.clone(), path, *kind))
                })
            })
            .collect::<Result<Vec<_>>>();
        match list {
            Ok(tasks) => self.add_tasks(tasks),
            Err(e) => self.notice(e.to_string()),
        }
    }

    /// Copy items into a folder and remove each original once its copy has arrived.
    pub(super) fn move_to(&mut self, items: Vec<(Node, Kind)>, folder: Node) {
        let list = items
            .into_iter()
            .map(|(from, kind)| {
                let path = folder.child(from.name())?;
                Ok(Transfer::new(from, path, kind))
            })
            .collect::<Result<Vec<_>>>();
        match list {
            Ok(tasks) => {
                self.jobs.extend(tasks.into_iter().map(|task| {
                    let mut job = Job::new(task);
                    job.route = job.task.route(&self.pool);
                    job.moving = true;
                    job
                }));
                self.start_next();
                self.save_jobs();
            }
            Err(e) => self.notice(e.to_string()),
        }
    }

    /// Files dropped from another program land in this folder.
    pub fn drop_paths(&mut self, paths: Vec<PathBuf>, to: Node) {
        let entries = paths
            .into_iter()
            .map(|p| (Node::Local(p), Kind::File))
            .collect();
        self.send_to(entries, &[to]);
    }

    /// Copy one item into a folder under another name.
    pub fn send_as(&mut self, from: Node, folder: Node, name: &str) {
        match folder.child(name) {
            Ok(to) => self.add_tasks(vec![Transfer::new(from, to, Kind::File)]),
            Err(e) => self.notice(e.to_string()),
        }
    }

    /// Copy one file into a folder over the one of its name there, without asking again.
    pub fn replace(&mut self, from: Node, folder: Node) {
        match folder.child(from.name()) {
            Ok(to) => {
                let mut task = Transfer::new(from, to, Kind::File);
                task.policy = Policy::Replace;
                self.add_tasks(vec![task])
            }
            Err(e) => self.notice(e.to_string()),
        }
    }

    /// Copy an item beside itself under a new name.
    pub fn duplicate(&mut self, side: Side) {
        let tasks = self
            .selection(side)
            .into_iter()
            .filter_map(|(from, kind)| {
                let to = from.parent().child(&copy_name(from.name())).ok()?;
                Some(Transfer::new(from, to, kind))
            })
            .collect();
        self.add_tasks(tasks);
    }

    pub(super) fn add_tasks(&mut self, tasks: Vec<Transfer>) {
        self.jobs.extend(tasks.into_iter().map(|task| {
            let mut job = Job::new(task);
            job.route = job.task.route(&self.pool);
            job
        }));
        self.start_next();
        self.save_jobs();
    }
    pub fn cancel(&mut self, index: usize) {
        self.cancel_job(index);
        self.save_jobs();
    }

    fn cancel_job(&mut self, index: usize) {
        let Some(mut change) = self.jobs.edit(index) else {
            return;
        };
        let job = &mut *change;
        job.progress.cancel.store(true, Relaxed);
        if !matches!(job.status, Status::Running) {
            if job.task.resume
                && job.same_route(&self.pool)
                && let Ok(temp) = job.task.partial()
            {
                let pool = self.pool.clone();
                self.runtime.spawn(async move {
                    let _ = temp.remove_file(&pool).await;
                });
            }
            job.task.resume = false;
            job.status = Status::Canceled;
            drop(change);
            self.uploaded_edit(index);
        }
    }
    pub fn pause(&mut self, index: usize) {
        let Some(mut change) = self.jobs.edit(index) else {
            return;
        };
        let job = &mut *change;
        match job.status {
            Status::Waiting => job.status = Status::Paused,
            Status::Running => job.progress.pause.store(true, Relaxed),
            _ => return,
        }
        drop(change);
        self.save_jobs();
    }
    /// Stop everything going to or from a host where it is, to carry on from there later.
    pub(super) fn pause_host(&mut self, host: &str) {
        for i in self.jobs.group(Group::Active).iter().collect::<Vec<_>>() {
            let mut job = self.jobs.edit(i).unwrap();
            if !job.task.hosts().any(|h| h == host) {
                continue;
            }
            match job.status {
                Status::Waiting => job.status = Status::Paused,
                Status::Running => job.progress.pause.store(true, Relaxed),
                _ => (),
            }
        }
        self.save_jobs();
    }

    pub(super) fn pause_waiting(&mut self, host: &str) {
        for i in self.jobs.group(Group::Active).iter().collect::<Vec<_>>() {
            let mut job = self.jobs.edit(i).unwrap();
            if matches!(job.status, Status::Waiting) && job.task.hosts().any(|h| h == host) {
                job.status = Status::Paused;
            }
        }
        self.save_jobs();
    }
    pub fn retry(&mut self, index: usize, restart: bool) {
        self.requeue(index, restart);
        self.start_next();
        self.save_jobs();
    }

    fn requeue(&mut self, index: usize, restart: bool) {
        let Some(mut change) = self.jobs.edit(index) else {
            return;
        };
        let job = &mut *change;
        if job.pending() {
            return;
        }
        if restart {
            if job.task.resume
                && job.same_route(&self.pool)
                && let Ok(temp) = job.task.partial()
            {
                let pool = self.pool.clone();
                self.runtime.spawn(async move {
                    let _ = temp.remove_file(&pool).await;
                });
            }
            job.task.id = fastrand::u64(..);
            job.task.confirmed = None;
            job.task.publish_pending = false;
            job.task.interrupted_source = None;
            job.task.resume = false;
        }
        if let Some(session) = job.edit.and_then(|id| self.edits.get_mut(&id)) {
            if let Some(hash) = session.pending.take()
                && let Some(guard) = &mut job.task.guard
            {
                guard.source = Some(hash);
            }
            session.uploading = Some(job.task.id);
        }
        job.reset();
        let missing: Vec<_> = job
            .task
            .hosts()
            .filter(|h| !self.pool.contains_key(*h) && !self.attempts.contains_key(*h))
            .map(str::to_string)
            .collect();
        drop(change);
        for host in missing {
            self.reopen(&host);
        }
    }
    pub fn resolve(&mut self, index: usize, policy: Policy, name: Option<String>) {
        self.answer(index, policy, name);
        self.start_next();
        self.save_jobs();
    }

    fn answer(&mut self, index: usize, policy: Policy, name: Option<String>) {
        let Some(mut change) = self.jobs.edit(index) else {
            return;
        };
        let job = &mut *change;
        let Status::Conflict(info) = &job.status else {
            return;
        };
        if let Some(name) = name {
            match job.task.to.parent().child(&name) {
                Ok(to) => job.task.to = to,
                Err(err) => {
                    drop(change);
                    self.notice(err.to_string());
                    return;
                }
            }
        }
        job.task.resolve(info, policy);
        drop(change);
        self.requeue(index, false);
    }

    pub(super) fn finished(
        &mut self,
        index: usize,
        id: u64,
        result: Result<()>,
        interrupted: bool,
    ) {
        // Clearing history or closing an edit can shift a live job's row.
        let index = if self.jobs.get(index).is_some_and(|job| job.task.id == id) {
            index
        } else if let Some((moved, _)) = self.jobs.find(id) {
            moved
        } else {
            return;
        };
        let mut asking = false;
        let mut change = self.jobs.edit(index).unwrap();
        let job = &mut *change;
        let destination = job.task.to.parent();
        let root = job.task.root.clone();
        job.checkpoint();
        if let Some(start) = job.started.take() {
            job.elapsed_ms = job
                .elapsed_ms
                .saturating_add(start.elapsed().as_millis() as u64);
        }
        if job.task.kind == Kind::File
            && !job.progress.cancel.load(Relaxed)
            && result.as_ref().is_err_and(|e| !e.is::<Conflict>())
        {
            job.task.resume = true;
        }
        let disconnected = job.task.hosts().any(|h| !self.pool.contains_key(h));
        job.status = match result {
            Ok(()) => {
                job.route = None;
                job.task.resume = false;
                job.task.publish_pending = false;
                job.task.interrupted_source = None;
                job.task.confirmed = None;
                Status::Done
            }
            Err(_) if job.progress.cancel.load(Relaxed) => Status::Canceled,
            Err(e)
                if e.is::<engine::transfer::RestartRequired>() && job.task.kind == Kind::File =>
            {
                job.restart_required = true;
                Status::Failed(format!("{e:#}"))
            }
            Err(_) if job.progress.pause.load(Relaxed) => Status::Paused,
            Err(e)
                if (interrupted || disconnected || job.progress.lost_channel())
                    && !e.is::<Conflict>() =>
            {
                let recoverable = job.task.hosts().all(|h| {
                    self.pool.contains_key(h)
                        || self.retries.contains_key(h)
                        || self.attempts.contains_key(h)
                });
                if recoverable {
                    job.interrupted(&e)
                } else {
                    Status::Failed(format!("{e:#}"))
                }
            }
            Err(e) => {
                if let Some(conflict) = e.downcast_ref::<Conflict>() {
                    asking = true;
                    Status::Conflict(conflict.clone())
                } else {
                    Status::Failed(format!("{e:#}"))
                }
            }
        };
        let landed = matches!(job.status, Status::Done).then(|| job.task.to.name().to_owned());
        // What was moved leaves where it came from, now that it is safely across. Anything
        // skipped on the way, or left because a folder was merged into one already there,
        // exists only in the original: then the original stays.
        let whole = job.skipped == 0 && job.task.policy != Policy::SkipExisting;
        let arrived_whole = landed.is_some() && job.moving && whole;
        let left_behind = landed.is_some() && job.moving && !whole;
        let moved = arrived_whole.then(|| (job.task.from.clone(), job.task.kind));
        let changed = landed.is_some() || job.task.kind == Kind::Folder || root.is_some();
        drop(change);
        self.uploaded_edit(index);
        if left_behind {
            self.notice("Not everything could be moved. The original stays where it was.");
        }
        if let Some((from, kind)) = moved {
            self.edit(
                from.parent(),
                engine::files::Edit::Delete(from.name().to_owned(), kind),
            );
        }
        if !changed {
            return;
        }
        let reduce_motion = self.preferences.reduce_motion;
        for tab in self.folders.iter_mut() {
            let Some(folder) = tab.node() else { continue };
            let lands_here = folder == destination;
            if lands_here
                && !reduce_motion
                && let Some(name) = &landed
            {
                tab.landed(name);
            }
            // Something sent with its parents changes the folder those parents are in.
            if lands_here || root.as_ref() == Some(&folder) || destination.within(&folder) {
                tab.changed = true;
            }
        }
        // An answer is wanted. If its row is not in a folder on show, the list must say so.
        if asking {
            self.asking = true;
        }
    }
}

#[cfg(test)]
mod tests;
