mod batch;
mod conflicts;
pub use conflicts::{Answer, copy_name};
mod scheduler;
use super::*;
pub use batch::Batch;

impl App {
    pub fn enqueue(&mut self, side: Side) {
        let to = self.node(if side == Side::Local {
            Side::Remote
        } else {
            Side::Local
        });
        self.copy_selection(side, to);
    }
    pub fn selection(&self, side: Side) -> Vec<(Node, Kind)> {
        let here = self.node(side);
        self.pane(side)
            .selection()
            .filter_map(|e| Some((here.child(&e.name).ok()?, e.kind)))
            .collect()
    }
    pub fn copy_selection(&mut self, side: Side, to: Node) {
        self.send_to(self.selection(side), to);
    }
    pub fn send_to(&mut self, items: Vec<(Node, Kind)>, to: Node) {
        let list = items
            .into_iter()
            .map(|(from, kind)| {
                let path = to.child(from.name())?;
                Ok(Transfer::new(from, path, kind))
            })
            .collect::<Result<Vec<_>>>();
        match list {
            Ok(tasks) => self.add_tasks(tasks),
            Err(e) => self.notice(e.to_string()),
        }
    }
    pub fn drop_paths(&mut self, paths: Vec<PathBuf>) {
        if self.connection.is_none() {
            self.notice("Connect to a host to upload files.");
            return;
        }
        let entries = paths
            .into_iter()
            .map(|p| (Node::Local(p), Kind::File))
            .collect();
        self.send_to(entries, self.node(Side::Remote));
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
            self.reopen(&host, self.connection.is_none() && !self.connecting());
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
            Err(e) if e.is::<crate::transfer::RestartRequired>() && job.task.kind == Kind::File => {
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
                // A compact queue floats over the file rows. Leave the answer visible.
                if self.view.has_sidebar()
                    && (job.edit.is_some() || !matches!(self.comparison, Comparison::Closed))
                {
                    self.view.transfers = true;
                }
                if let Some(conflict) = e.downcast_ref::<Conflict>() {
                    Status::Conflict(conflict.clone())
                } else {
                    Status::Failed(format!("{e:#}"))
                }
            }
        };
        let landed = matches!(job.status, Status::Done).then(|| job.task.to.name().to_owned());
        let changed = landed.is_some() || job.task.kind == Kind::Folder || root.is_some();
        drop(change);
        self.uploaded_edit(index);
        if !changed {
            return;
        }
        for side in [Side::Local, Side::Remote] {
            let folder = self.node(side);
            if folder == destination
                && let Some(name) = &landed
            {
                self.view.arrived(side, name);
            }
            if folder == destination || root.as_ref() == Some(&folder) {
                self.changed[side as usize] = true;
            }
        }
    }
}
