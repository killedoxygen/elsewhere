mod scheduler;
use super::*;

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
        self.jobs.extend(tasks.into_iter().map(Job::new));
        self.start_next();
        self.save_jobs();
    }
    pub fn prepare_to_close(&mut self) {
        self.send.0.request_repaint();
        for job in &mut self.jobs {
            if !job.pending() {
                continue;
            }
            let cancel = self.book.private || job.edit.is_some();
            if matches!(job.status, Status::Running) {
                if cancel {
                    job.progress.cancel.store(true, Relaxed);
                } else {
                    job.progress.pause.store(true, Relaxed);
                }
            } else {
                job.status = if cancel {
                    Status::Canceled
                } else {
                    Status::Paused
                };
            }
        }
        self.save_jobs();
    }

    pub fn cancel(&mut self, index: usize) {
        let Some(job) = self.jobs.get_mut(index) else {
            return;
        };
        job.progress.cancel.store(true, Relaxed);
        if !matches!(job.status, Status::Running) {
            if job.task.resume
                && let Ok(temp) = job.task.partial()
            {
                let pool = self.pool.clone();
                self.runtime.spawn(async move {
                    let _ = temp.remove_file(&pool).await;
                });
            }
            job.task.resume = false;
            job.status = Status::Canceled;
            self.uploaded_edit(index);
            self.save_jobs();
        }
    }
    pub fn pause(&mut self, index: usize) {
        let Some(job) = self.jobs.get_mut(index) else {
            return;
        };
        match job.status {
            Status::Waiting => job.status = Status::Paused,
            Status::Running => job.progress.pause.store(true, Relaxed),
            _ => return,
        }
        self.save_jobs();
    }
    pub(super) fn pause_waiting(&mut self, host: &str) {
        for job in &mut self.jobs {
            if matches!(job.status, Status::Waiting) && job.task.hosts().any(|h| h == host) {
                job.status = Status::Paused;
            }
        }
        self.save_jobs();
    }
    pub fn retry(&mut self, index: usize, restart: bool) {
        let Some(job) = self.jobs.get_mut(index) else {
            return;
        };
        if job.pending() {
            return;
        }
        if restart {
            if job.task.resume
                && let Ok(temp) = job.task.partial()
            {
                let pool = self.pool.clone();
                self.runtime.spawn(async move {
                    let _ = temp.remove_file(&pool).await;
                });
            }
            job.task.id = fastrand::u64(..);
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
        for host in missing {
            self.reopen(&host, self.connection.is_none() && !self.connecting());
        }
        self.start_next();
        self.save_jobs();
    }
    pub fn resolve(&mut self, index: usize, policy: Policy, name: Option<String>) {
        let Some(job) = self.jobs.get_mut(index) else {
            return;
        };
        if let Some(name) = name {
            match job.task.to.parent().child(&name) {
                Ok(to) => job.task.to = to,
                Err(err) => {
                    self.notice(err.to_string());
                    return;
                }
            }
        }
        if let Some(guard) = &mut job.task.guard {
            guard.destination = None;
        }
        job.task.policy = policy;
        self.retry(index, false);
    }

    pub(super) fn finished(&mut self, id: u64, result: Result<()>) {
        let Some(index) = self.jobs.iter().position(|j| j.task.id == id) else {
            return;
        };
        let job = &mut self.jobs[index];
        let destination = job.task.to.parent();
        let root = job.task.root.clone();
        if let Some((kind, _)) = job.progress.source.get() {
            job.task.kind = *kind;
        }
        let disconnected = job.task.hosts().any(|h| !self.pool.contains_key(h));
        job.transferred = job.progress.bytes.load(Relaxed);
        job.skipped = job.progress.skipped.load(Relaxed);
        job.status = match result {
            Ok(()) => Status::Done,
            Err(_) if job.progress.cancel.load(Relaxed) => Status::Canceled,
            Err(_) if job.progress.pause.load(Relaxed) => {
                job.task.resume = true;
                Status::Paused
            }
            Err(e) if disconnected => {
                job.task.resume = true;
                job.progress = Arc::default();
                if job.task.hosts().any(|h| self.retries.contains_key(h)) {
                    Status::Waiting
                } else {
                    Status::Failed(e.to_string())
                }
            }
            Err(e) => {
                self.view.transfers = true;
                if let Some(conflict) = e.downcast_ref::<Conflict>() {
                    Status::Conflict(conflict.clone())
                } else {
                    job.task.resume = true;
                    Status::Failed(format!("{e:#}"))
                }
            }
        };
        self.uploaded_edit(index);
        self.start_next();
        for side in [Side::Local, Side::Remote] {
            let folder = self.node(side);
            if folder == destination || root.as_ref() == Some(&folder) {
                self.mark_changed(side);
            }
        }
    }
}
