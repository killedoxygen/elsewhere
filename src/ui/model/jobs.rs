//! Reading a transfer: how far along it is and where it lands.
use crate::{
    app::{Job, Status},
    files::{Kind, Location},
    pane::Side,
    ui::{format, icons::Icon},
};
use std::sync::atomic::Ordering::Relaxed;

/// Still to do: running or waiting its turn.
pub fn pending(job: &Job) -> bool {
    job.pending()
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

fn rate(job: &Job) -> u64 {
    let elapsed = job
        .started
        .map_or(0.1, |start| start.elapsed().as_secs_f64().max(0.1));
    let bytes = job
        .progress
        .bytes
        .load(Relaxed)
        .saturating_sub(job.progress.reused.load(Relaxed));
    (bytes as f64 / elapsed) as u64
}

pub fn total_rate(jobs: &[Job]) -> Option<String> {
    let total = jobs
        .iter()
        .filter(|j| matches!(j.status, Status::Running))
        .map(rate)
        .sum::<u64>();
    (total > 0).then(|| format!("{}/s", format::bytes(total)))
}

pub fn pace(job: &Job) -> Pace {
    let done = job.progress.bytes.load(Relaxed);
    let fraction = match job.progress.source.get() {
        Some((Kind::File, size)) if *size > 0 => Some((done as f32 / *size as f32).min(1.)),
        _ => None,
    };
    Pace {
        amount: fraction.map_or_else(
            || format::bytes(done),
            |f| format!("{}%", (f * 100.) as u32),
        ),
        rate: format!("{}/s", format::bytes(rate(job))),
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
    Icon::for_entry(job.task.to.name(), kind)
}

pub fn destination(job: &Job) -> (Side, Location) {
    let path = job.task.to.parent().location();
    (
        if job.task.upload() {
            Side::Remote
        } else {
            Side::Local
        },
        path,
    )
}
