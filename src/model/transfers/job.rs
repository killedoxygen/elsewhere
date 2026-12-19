//! One transfer in the queue, and how the queue is saved.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub enum Status {
    Waiting,
    Running,
    Paused,
    Conflict(Conflict),
    Done,
    Failed(String),
    Canceled,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Job {
    pub task: Transfer,
    pub status: Status,
    #[serde(skip)]
    pub progress: Arc<Progress>,
    #[serde(skip)]
    pub started: Option<Instant>,
    pub transferred: u64,
    pub skipped: u64,
    pub created: std::time::SystemTime,
    #[serde(skip)]
    pub edit: Option<u64>,
    #[serde(default)]
    pub interruptions: u8,
    #[serde(default)]
    pub elapsed_ms: u64,
    #[serde(default)]
    pub verified: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<engine::transfer::Fingerprint>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub restart_required: bool,
    /// Consumed by the first attempt. Never replay a delete after restart.
    #[serde(skip)]
    pub moving: bool,
    #[serde(skip)]
    pub(super) copy_group: Option<u64>,
}

impl Job {
    pub const RETRY_LIMIT: u8 = 3;

    pub fn new(task: Transfer) -> Self {
        Self {
            task,
            status: Status::Waiting,
            progress: Arc::default(),
            started: None,
            transferred: 0,
            skipped: 0,
            created: std::time::SystemTime::now(),
            edit: None,
            interruptions: 0,
            elapsed_ms: 0,
            verified: 0,
            sha256: None,
            route: None,
            restart_required: false,
            moving: false,
            copy_group: None,
        }
    }
    pub fn same_route(&self, pool: &Pool) -> bool {
        self.route.is_none() || self.route == self.task.route(pool)
    }
    pub(in crate::model) fn checkpoint(&mut self) {
        self.transferred = self.progress.bytes.load(Relaxed);
        self.verified = self.progress.verified.load(Relaxed);
        self.sha256 = self.progress.digest.get().cloned();
        self.skipped = self.progress.skipped.load(Relaxed);
        if let Some(source) = self.progress.source.get() {
            if source.kind == Kind::Folder {
                self.task.resume = self.progress.folder_started.load(Relaxed)
                    || (self.task.kind == Kind::Folder && self.task.resume);
            }
            self.task.kind = source.kind;
            if source.kind == Kind::File && self.edit.is_none() {
                self.task.interrupted_source = Some(source.clone());
                self.task.publish_pending |= self.progress.publishing.load(Relaxed);
            }
        }
        if self.progress.striped.load(Relaxed) {
            self.task.confirmed = Some(self.transferred);
        }
    }

    pub fn pending(&self) -> bool {
        matches!(self.status, Status::Running | Status::Waiting)
    }

    /// A running job stays active until its worker acknowledges the pause.
    pub(super) fn pause(&mut self) -> bool {
        match self.status {
            Status::Waiting => self.status = Status::Paused,
            Status::Running => self.progress.pause.store(true, Relaxed),
            _ => return false,
        }
        true
    }

    pub(super) fn discard_partial(&mut self, pool: &Pool, runtime: &Runtime) {
        if self.task.resume && self.same_route(pool) {
            let task = self.task.clone();
            let pool = pool.clone();
            runtime.spawn(async move {
                let _ = task.discard_partial(&pool).await;
            });
        }
        self.task.resume = false;
    }

    /// Reset this job and report the hosts that still need a connection.
    pub(super) fn prepare_retry(
        &mut self,
        pool: &Pool,
        attempts: &BTreeMap<String, Attempt>,
    ) -> impl Iterator<Item = String> {
        self.reset();
        self.task
            .hosts()
            .filter(|h| !pool.contains_key(*h) && !attempts.contains_key(*h))
            .map(str::to_owned)
    }

    pub fn retained(&self) -> bool {
        self.pending()
            || matches!(self.status, Status::Paused | Status::Conflict(_))
            || ((self.edit.is_some() || self.task.resume)
                && matches!(self.status, Status::Failed(_)))
    }
    // Independent of the connection retry counter. A server that lets us
    // reconnect but drops every copy must not restart a job forever.
    pub(in crate::model) fn interrupted(&mut self, reason: &anyhow::Error) -> Status {
        if self.interruptions >= Self::RETRY_LIMIT {
            return Status::Failed(format!(
                "The connection kept dropping. Retry when it is stable. {reason:#}"
            ));
        }
        self.interruptions += 1;
        self.progress = Arc::default();
        self.started = None;
        Status::Waiting
    }

    pub fn reset(&mut self) {
        self.moving = false;
        self.restart_required = false;
        self.interruptions = 0;
        self.progress = Arc::default();
        self.started = None;
        self.status = Status::Waiting;
        self.transferred = 0;
        self.skipped = 0;
    }
}

pub(in crate::model) fn restore(list: &mut [Job]) {
    for job in list {
        job.moving = false;
        if job.pending() {
            // A waiting file may have started since the last checkpoint. Its
            // private partial must pass the same prefix check as a paused copy.
            job.task.resume |= job.task.kind == Kind::File;
            // A crash can also happen after publication but before the next
            // history snapshot. Reconcile existing files before writing again.
            job.task.publish_pending |= job.task.kind == Kind::File;
            job.status = Status::Paused;
        }
        job.progress.bytes.store(job.transferred, Relaxed);
    }
}

impl Model {
    /// Coalesce automatic refreshes and snapshots during a burst. User actions
    /// save directly, and the final completion always flushes immediately.
    pub(in crate::model) fn flush_completions(&mut self, finished: bool) {
        if !finished && self.checkpoint.is_none() {
            return;
        }
        if self.jobs.running().len() > 0 {
            let delay = Duration::from_millis(180);
            match self.checkpoint {
                None => {
                    self.checkpoint = Some(Instant::now() + delay);
                    self.wake_after(delay);
                    return;
                }
                Some(deadline) if Instant::now() < deadline => return,
                _ => {}
            }
        }
        self.checkpoint = None;
        self.save_jobs();
        let changed: Vec<TabId> = self
            .folders
            .iter_mut()
            .filter_map(|tab| std::mem::take(&mut tab.changed).then_some(tab.id))
            .collect();
        for id in changed {
            self.mark_changed(id);
        }
    }

    pub fn save_jobs(&self) {
        self.save_activity(false);
    }

    fn save_activity(&self, clear: bool) {
        let Some(history) = &self.history else { return };
        if self.book.private && !clear {
            return;
        }
        let snapshot = if self.book.private {
            Vec::new()
        } else {
            self.jobs.snapshot()
        };
        history.save(|pending| {
            pending.jobs = Some(snapshot);
            if clear {
                pending.book = Some(self.book.clone());
                pending.clear = true;
            }
        });
    }
    pub fn clear_history(&mut self) {
        if self.preferences.reopen_tabs {
            self.reopen_tabs(false);
        }
        self.visited.clear();
        self.jobs.retain(Job::retained);
        self.save_activity(true);
    }
}
