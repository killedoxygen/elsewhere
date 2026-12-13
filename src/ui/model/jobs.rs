//! Reading a transfer: how far along it is and where it lands.
use crate::{
    app::{Job, Status},
    files::{Kind, Location},
    pane::Side,
    transfer::Direction,
    ui::{format, icons::Icon},
};
use std::sync::atomic::Ordering::Relaxed;

/// Still to do: running or waiting its turn.
pub fn pending(job: &Job) -> bool {
    matches!(job.status, Status::Running | Status::Waiting)
}

pub fn running(jobs: &[Job]) -> Option<&Job> {
    jobs.iter().find(|j| matches!(j.status, Status::Running))
}

pub struct Pace {
    /// A percentage when the size is known, bytes so far when it is not.
    pub amount: String,
    pub rate: String,
    pub fraction: Option<f32>,
}

pub fn pace(job: &Job) -> Pace {
    let done = job.progress.bytes.load(Relaxed);
    let elapsed = job
        .started
        .map_or(0.1, |start| start.elapsed().as_secs_f64().max(0.1));
    let fraction = match job.progress.source.get() {
        Some((Kind::File, size)) if *size > 0 => Some((done as f32 / *size as f32).min(1.)),
        _ => None,
    };
    Pace {
        amount: fraction.map_or_else(
            || format::bytes(done),
            |f| format!("{}%", (f * 100.) as u32),
        ),
        rate: format!("{}/s", format::bytes((done as f64 / elapsed) as u64)),
        fraction,
    }
}

pub fn bytes_moved(job: &Job) -> String {
    format::bytes(job.progress.bytes.load(Relaxed))
}

pub fn icon(job: &Job) -> Icon {
    let kind = job
        .progress
        .source
        .get()
        .map_or(job.task.kind, |&(kind, _)| kind);
    Icon::for_entry(&job.task.name, kind)
}

/// True when this job is writing into the folder `path` on `side`.
pub fn lands_in(job: &Job, path: &Location) -> bool {
    match path {
        Location::Local(p) => job.task.dir == Direction::Download && p == &job.task.local,
        Location::Remote(p) => job.task.dir == Direction::Upload && p == &job.task.remote,
    }
}

/// The pane a finished job can be revisited in, and the folder to open there.
pub fn destination(job: &Job) -> (Side, Location) {
    match job.task.dir {
        Direction::Download => (Side::Local, Location::Local(job.task.local.clone())),
        Direction::Upload => (Side::Remote, Location::Remote(job.task.remote.clone())),
    }
}
