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
}

impl Job {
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
        }
    }
    pub fn pending(&self) -> bool {
        matches!(self.status, Status::Running | Status::Waiting)
    }
    pub fn retained(&self) -> bool {
        self.pending()
            || matches!(self.status, Status::Paused | Status::Conflict(_))
            || (self.edit.is_some() && matches!(self.status, Status::Failed(_)))
    }
    pub fn target(&self) -> &str {
        self.task
            .to
            .host()
            .or(self.task.from.host())
            .unwrap_or("Local")
    }
    pub fn reset(&mut self) {
        self.progress = Arc::default();
        self.started = None;
        self.status = Status::Waiting;
        self.transferred = 0;
        self.skipped = 0;
    }
}

pub(super) fn restore() -> Vec<Job> {
    let mut list: Vec<Job> = store::load("transfers.json");
    for job in &mut list {
        if job.pending() {
            job.task.resume |= matches!(job.status, Status::Running);
            job.status = Status::Paused;
        }
        job.progress.bytes.store(job.transferred, Relaxed);
    }
    list
}

impl App {
    pub fn save_jobs(&self) {
        let snapshot = if self.book.private {
            Vec::new()
        } else {
            self.jobs
                .iter()
                .rev()
                .filter(|j| j.edit.is_none())
                .enumerate()
                .filter(|(index, j)| *index < 200 || j.retained())
                .map(|(_, j)| j.clone())
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect()
        };
        self.history.save(snapshot);
    }
    pub fn clear_history(&mut self) {
        self.book.recent.clear();
        self.jobs.retain(Job::retained);
        self.save_book();
        self.save_jobs();
    }
}
