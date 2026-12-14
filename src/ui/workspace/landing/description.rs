//! A transfer's description and available actions depend on its state and the room left.
use super::{Arrival, Reply};
use crate::{
    model::{Answer, Job, Status},
    ui::words,
};
use engine::transfer::Conflict;
use explorer::{Kind, view::Mark};
use kit::format;
use std::sync::atomic::Ordering::Relaxed;

fn verb(job: &Job) -> &'static str {
    match (job.task.from.host(), job.task.to.host()) {
        (None, Some(_)) => "Uploading",
        (Some(_), None) => "Downloading",
        _ => "Copying",
    }
}

/// How much a row with buttons on it can say beside its name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Room {
    /// Only the name and the buttons fit.
    None,
    Words,
    Sentence,
}

impl Room {
    pub(super) fn of(width: f32) -> Self {
        if width >= 660. {
            Self::Sentence
        } else if width >= 440. {
            Self::Words
        } else {
            Self::None
        }
    }
}

/// The two versions of a conflict, in words that tell them apart. With room, both dates or
/// sizes are said; without, only which way they differ, so nothing is ever cut short.
fn versions(conflict: &Conflict, room: Room) -> String {
    if room == Room::None {
        return String::new();
    }
    let roomy = room == Room::Sentence;
    let (here, arriving) = (&conflict.existing, &conflict.incoming);
    let files = here.kind == Kind::File && arriving.kind == Kind::File;
    let dated = here.modified != arriving.modified
        && here.modified.is_some()
        && arriving.modified.is_some();
    if dated && roomy {
        format!(
            "here {}, arriving {}",
            format::date(here.modified),
            format::date(arriving.modified)
        )
    } else if dated {
        if here.modified < arriving.modified {
            "older here"
        } else {
            "newer here"
        }
        .into()
    } else if files && here.size != arriving.size && roomy {
        format!(
            "here {}, arriving {}",
            format::bytes(here.size),
            format::bytes(arriving.size)
        )
    } else if files && here.size != arriving.size {
        if here.size < arriving.size {
            "smaller here"
        } else {
            "larger here"
        }
        .into()
    } else {
        "already here".into()
    }
}

pub(super) fn arrival(job: &Job, room: Room) -> Arrival {
    let mut mark = Mark::default();
    let mut replies = Vec::new();
    match &job.status {
        Status::Running => {
            let pace = words::jobs::pace(job);
            mark.fill = Some((job.task.id, pace.fraction.unwrap_or(0.)));
            mark.amount = Some(pace.amount.into());
            mark.when = Some(pace.phase.unwrap_or(verb(job)).into());
            mark.moving = true;
        }
        Status::Waiting => {
            mark.when = Some(words::jobs::waiting(job).into());
            mark.dim = true;
        }
        Status::Paused => {
            mark.when = Some("Paused".into());
            mark.dim = true;
        }
        Status::Conflict(conflict) => {
            mark.note = Some(versions(conflict, room).into())
                .filter(|note: &gpui::SharedString| !note.is_empty());
            for (answer, title) in [
                (Answer::Skip, "Skip"),
                (Answer::Replace, "Replace"),
                (Answer::Merge, "Merge"),
                (Answer::KeepBoth, "Keep both"),
            ] {
                if answer.applies(job, false) {
                    mark.answers.push(title.into());
                    replies.push(Reply::Answer(answer));
                }
            }
        }
        Status::Failed(error) => {
            let done = job.progress.bytes.load(Relaxed);
            let share = job
                .progress
                .source
                .get()
                .filter(|meta| meta.kind == Kind::File && meta.size > 0)
                .map(|meta| (done as f32 / meta.size as f32 * 100.).min(100.) as u32);
            let reason = words::jobs::short_reason(error);
            mark.note = match (share.filter(|share| *share > 0), room) {
                (_, Room::None) => None,
                (Some(share), Room::Sentence) => Some(format!("stopped at {share}%, {reason}")),
                (Some(share), Room::Words) => Some(format!("stopped at {share}%")),
                (None, Room::Sentence) => Some(format!("did not arrive, {reason}")),
                (None, Room::Words) => Some("did not arrive".to_owned()),
            }
            .map(Into::into);
            mark.alarm = true;
            mark.answers = vec![
                "Remove".into(),
                if job.restart_required {
                    "Start over".into()
                } else {
                    "Try again".into()
                },
            ];
            replies = vec![
                Reply::Remove,
                if job.restart_required {
                    Reply::StartOver
                } else {
                    Reply::TryAgain
                },
            ];
        }
        Status::Done | Status::Canceled => (),
    }
    Arrival {
        id: job.task.id,
        mark,
        replies,
    }
}
