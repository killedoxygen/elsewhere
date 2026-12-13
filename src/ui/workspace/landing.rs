//! What is on its way into the folders in front. A file in flight shows on its own row, in
//! the folder it is headed for: filling in, waiting its turn, or asking what to do.
use super::*;
use crate::model::{Answer, Job, Status};
use engine::transfer::{Conflict, Node};
use explorer::{
    Entry, Kind,
    view::{Ghost, Mark},
};
use kit::format;
use std::sync::atomic::Ordering::Relaxed;

/// What a button on a row does to the transfer the row is about.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum Reply {
    Answer(Answer),
    Remove,
    TryAgain,
    StartOver,
}

/// One transfer, as the row it lands on says it.
pub(in crate::ui) struct Arrival {
    pub job: usize,
    pub id: u64,
    pub mark: Mark,
    pub replies: Vec<Reply>,
}

/// Everything heading into one folder.
#[derive(Default)]
pub(in crate::ui) struct Landing {
    /// By the path under the folder: a name, or several joined by slashes in a tree.
    pub rows: HashMap<String, Arrival>,
    /// The ones not listed yet, which get rows of their own.
    pub ghosts: Vec<Ghost>,
}

/// Waiting files past this many are counted in the heading, not drawn.
const WAITING_SHOWN: usize = 8;

fn verb(job: &Job) -> &'static str {
    match (job.task.from.host(), job.task.to.host()) {
        (None, Some(_)) => "Uploading",
        (Some(_), None) => "Downloading",
        _ => "Copying",
    }
}

/// The two versions of a conflict, in the fewest words that tell them apart.
fn versions(conflict: &Conflict) -> String {
    let (here, arriving) = (&conflict.existing, &conflict.incoming);
    let files = here.kind == Kind::File && arriving.kind == Kind::File;
    if here.modified != arriving.modified && here.modified.is_some() && arriving.modified.is_some()
    {
        format!(
            "here {}, arriving {}",
            format::date(here.modified),
            format::date(arriving.modified)
        )
    } else if files && here.size != arriving.size {
        format!(
            "here {}, arriving {}",
            format::bytes(here.size),
            format::bytes(arriving.size)
        )
    } else {
        "is already here".into()
    }
}

fn arrival(index: usize, job: &Job) -> Arrival {
    let mut mark = Mark::default();
    let mut replies = Vec::new();
    match &job.status {
        Status::Running => {
            let pace = words::jobs::pace(job);
            mark.fill = Some((job.task.id, pace.fraction.unwrap_or(0.)));
            mark.status =
                Some(format!("{}   {}", pace.amount, pace.phase.unwrap_or(verb(job))).into());
            mark.moving = true;
        }
        Status::Waiting => {
            mark.status = Some(words::jobs::waiting(job).into());
            mark.dim = true;
        }
        Status::Paused => {
            mark.status = Some("Paused".into());
            mark.dim = true;
        }
        Status::Conflict(conflict) => {
            mark.note = Some(versions(conflict).into());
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
            mark.note = Some(
                match share {
                    Some(share) if share > 0 => format!("stopped at {share}%, {reason}"),
                    _ => format!("did not arrive, {reason}"),
                }
                .into(),
            );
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
        job: index,
        id: job.task.id,
        mark,
        replies,
    }
}

impl Desktop {
    /// Work out, once a frame, what is heading into the folders in front.
    pub(in crate::ui) fn land(&mut self) {
        self.landing.clear();
        let jobs = &self.app.jobs;
        let fronts: Vec<(TabId, Node)> = [Side::Left, Side::Right]
            .into_iter()
            .filter_map(|side| {
                let tab = self.app.folders.front(side);
                Some((tab.id, tab.node()?))
            })
            .collect();
        if fronts.is_empty() {
            return;
        }
        let asking = jobs
            .group(crate::model::Group::Review)
            .iter()
            .chain(jobs.group(crate::model::Group::Failed).iter());
        let active = jobs.group(crate::model::Group::Active).iter();
        let mut waiting = HashMap::<TabId, usize>::new();
        for index in asking.chain(active) {
            let job = &jobs[index];
            let to = &job.task.to;
            let parent = to.parent();
            for (id, folder) in &fronts {
                let relative = if &parent == folder {
                    Some(to.name().to_owned())
                } else if to.within(folder) {
                    relative(folder, to)
                } else {
                    None
                };
                let Some(relative) = relative else { continue };
                if matches!(job.status, Status::Waiting) {
                    let seen = waiting.entry(*id).or_default();
                    *seen += 1;
                    if *seen > WAITING_SHOWN {
                        continue;
                    }
                }
                self.landing
                    .entry(*id)
                    .or_default()
                    .rows
                    .insert(relative, arrival(index, job));
            }
        }
        // Whatever is not listed yet gets a row of its own, where it will sort.
        for (id, _) in &fronts {
            let Some(landing) = self.landing.get_mut(id) else {
                continue;
            };
            let Some(tab) = self.app.folders.tab(*id) else {
                continue;
            };
            for (name, arrival) in &landing.rows {
                if name.contains('/') || tab.folder.find(name).is_some() {
                    continue;
                }
                let job = &self.app.jobs[arrival.job];
                let source = job.progress.source.get();
                landing.ghosts.push(Ghost {
                    id: arrival.id,
                    entry: Entry {
                        name: name.clone(),
                        kind: source.map_or(job.task.kind, |meta| meta.kind),
                        size: source.map_or(0, |meta| meta.size),
                        modified: None,
                        hidden: name.starts_with('.'),
                        target: None,
                        permissions: None,
                    },
                    mark: arrival.mark.clone(),
                });
            }
        }
    }

    /// Whether a transfer that is asking has a row on show to ask on.
    pub(in crate::ui) fn answer_in_view(&self) -> bool {
        let fronts: Vec<Node> = [Side::Left, Side::Right]
            .into_iter()
            .filter(|&side| self.visible(side))
            .filter_map(|side| self.app.node(side))
            .collect();
        self.app
            .jobs
            .group(crate::model::Group::Review)
            .iter()
            .all(|index| {
                let job = &self.app.jobs[index];
                job.edit.is_none() && fronts.contains(&job.task.to.parent())
            })
    }

    /// Do what a button on a row says about the transfer the row is about.
    pub(in crate::ui) fn reply(&mut self, tab: TabId, id: u64, choice: usize) {
        let Some((index, reply)) = self.landing.get(&tab).and_then(|landing| {
            let arrival = landing.rows.values().find(|arrival| arrival.id == id)?;
            Some((arrival.job, *arrival.replies.get(choice)?))
        }) else {
            return;
        };
        self.apply(match reply {
            Reply::Answer(answer) => Action::Answer(vec![id], answer),
            Reply::Remove => Action::Cancel(index),
            Reply::TryAgain => Action::Retry(index, false),
            Reply::StartOver => Action::Retry(index, true),
        });
    }
}

/// The path of `to` under `folder`, with slashes.
fn relative(folder: &Node, to: &Node) -> Option<String> {
    match (folder, to) {
        (Node::Local(folder), Node::Local(to)) => Some(
            to.strip_prefix(folder)
                .ok()?
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/"),
        ),
        (Node::Remote(_, folder), Node::Remote(_, to)) => to
            .strip_prefix(folder.trim_end_matches('/'))?
            .strip_prefix('/')
            .map(str::to_owned),
        _ => None,
    }
}
