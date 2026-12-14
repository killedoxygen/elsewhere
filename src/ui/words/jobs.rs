//! Reading a transfer: how far along it is and where it lands.
use crate::model::{Job, Jobs};
use engine::transfer::Node;
use explorer::Kind;
use kit::{Icon, format};
use std::sync::atomic::Ordering::Relaxed;

pub struct Pace {
    /// A percentage when the size is known, bytes so far when it is not.
    pub amount: String,
    pub rate: String,
    pub fraction: Option<f32>,
    pub phase: Option<&'static str>,
}

pub fn waiting(job: &Job) -> String {
    if job.interruptions > 0 {
        format!("Retry {} of {}", job.interruptions, Job::RETRY_LIMIT)
    } else {
        "Waiting".into()
    }
}

pub fn rate(job: &Job) -> u64 {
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

pub fn pace(job: &Job) -> Pace {
    let done = job.progress.bytes.load(Relaxed);
    let fraction = match job.progress.source.get() {
        Some(meta) if meta.kind == Kind::File && meta.size > 0 => {
            Some((done as f32 / meta.size as f32).min(1.))
        }
        _ => None,
    };
    Pace {
        phase: if job.progress.checking.load(Relaxed) > 0 {
            Some("Checking")
        } else if fraction == Some(1.) {
            Some("Finishing")
        } else {
            None
        },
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
        .map_or(job.task.kind, |meta| meta.kind);
    explorer::view::object_for(job.task.to.name(), kind, job.task.to.host().is_none())
}

/// How far along everything heading into a folder is, when anything is.
pub fn arriving(jobs: &Jobs, folder: &Node) -> Option<f32> {
    let (mut done, mut total) = (0u64, 0u64);
    let mut any = false;
    for i in jobs.running() {
        let job = &jobs[i];
        let to = job.task.to.parent();
        if &to != folder && !to.within(folder) {
            continue;
        }
        any = true;
        done += job.progress.bytes.load(Relaxed);
        total += job.progress.source.get().map_or(0, |meta| meta.size);
    }
    any.then(|| {
        if total == 0 {
            0.
        } else {
            (done as f32 / total as f32).min(1.)
        }
    })
}

/// A failure said in a few words, for a row. The full text stays in the transfer's sheet.
pub fn short_reason(error: &str) -> String {
    let reason = error.to_lowercase();
    if [
        "out of space",
        "no space left",
        "disk full",
        "quota exceeded",
    ]
    .iter()
    .any(|s| reason.contains(s))
    {
        return "out of space at the destination".into();
    }
    let line = error.lines().next().unwrap_or(error);
    let last = line.rsplit(": ").next().unwrap_or(line).trim();
    let mut words = last.trim_end_matches('.').to_owned();
    if let Some(first) = words.get(..1) {
        words = first.to_lowercase() + &words[1..];
    }
    words
}
