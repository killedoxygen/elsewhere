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
    /// Rows outside the current view stay actionable without stealing scroll focus.
    pub pinned: Vec<Ghost>,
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

/// How much a row with buttons on it can say beside its name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Room {
    /// Only the name and the buttons fit.
    None,
    Words,
    Sentence,
}

impl Room {
    fn of(width: f32) -> Self {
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

fn arrival(index: usize, job: &Job, room: Room) -> Arrival {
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
        // A row with its answers on it says as much as its folder's width leaves room for.
        let layout = self.layout;
        let folders = &self.app.folders;
        let room = |id: TabId| {
            folders
                .side_of(id)
                .map_or(Room::Words, |side| Room::of(layout.pane(side)))
        };
        for (id, folder) in &fronts {
            let incoming = self.app.jobs.incoming(folder, WAITING_SHOWN);
            for &index in incoming.iter() {
                let job = &self.app.jobs[index];
                let Some(relative) = relative(folder, &job.task.to) else {
                    continue;
                };
                self.landing
                    .entry(*id)
                    .or_default()
                    .rows
                    .insert(relative, arrival(index, job, room(*id)));
            }
        }
        for (id, _) in &fronts {
            let Some(landing) = self.landing.get_mut(id) else {
                continue;
            };
            let Some(tab) = self.app.folders.tab(*id) else {
                continue;
            };
            let pane = &tab.folder;
            let state = self.states.get(id).unwrap_or(&self.blank);
            let mut candidates = Vec::new();
            for (relative, arrival) in &landing.rows {
                let job = &self.app.jobs[arrival.job];
                let name = job.task.to.name();
                let nested = relative.contains('/');
                let under = nested.then(|| job.task.to.parent().location());
                let listed = pane.displayed(relative);
                let visible = listed.is_some() || pane.shows_arrival(under.as_ref(), name);
                let attention = !arrival.replies.is_empty() || arrival.mark.moving;
                if !attention && (listed.is_some() || !visible) {
                    continue;
                }
                let source = job.progress.source.get();
                let ghost = Ghost {
                    id: arrival.id,
                    entry: Entry {
                        name: name.to_owned(),
                        kind: source.map_or(job.task.kind, |m| m.kind),
                        size: source.map_or(0, |m| m.size),
                        modified: None,
                        hidden: name.starts_with('.'),
                        target: None,
                        details: Default::default(),
                        permissions: None,
                    },
                    mark: arrival.mark.clone(),
                    under,
                };
                if visible && listed.is_none() {
                    landing.ghosts.push(ghost.clone());
                }
                if attention {
                    candidates.push((relative, listed, ghost))
                }
            }
            let lines = view::Lines::new(pane, &mut landing.ghosts);
            let positions: HashMap<_, _> = landing
                .ghosts
                .iter()
                .enumerate()
                .map(|(i, g)| (g.id, lines.ghost_line(i)))
                .collect();
            for (relative, listed, mut ghost) in candidates {
                let line = listed
                    .map(|r| lines.line_of(r))
                    .or_else(|| positions.get(&ghost.id).copied());
                let compact = matches!(
                    pane.mode(),
                    explorer::folder::Mode::Icons | explorer::folder::Mode::Columns
                );
                if (compact && !ghost.mark.answers.is_empty())
                    || !line.is_some_and(|line| state.sees(pane.mode(), line))
                {
                    if let Some((parent, _)) = relative.rsplit_once('/') {
                        ghost.entry.name = format!("{} in {parent}", ghost.entry.name);
                    }
                    landing.pinned.push(ghost);
                }
            }
            landing
                .pinned
                .sort_by_key(|g| (g.mark.answers.is_empty(), g.id));
        }
    }

    /// Whether a transfer that is asking has a row on show to ask on.
    pub(in crate::ui) fn answer_in_view(&self) -> bool {
        let fronts: Vec<Node> = [Side::Left, Side::Right]
            .into_iter()
            .filter(|&side| self.visible(side))
            .filter(|&side| !self.comparing() && !self.searching(self.app.folders.front(side).id))
            .filter_map(|side| self.app.node(side))
            .collect();
        self.app
            .jobs
            .group(crate::model::Group::Review)
            .iter()
            .all(|index| {
                fronts
                    .iter()
                    .any(|folder| self.app.jobs[index].task.to.within(folder))
            })
    }

    /// Do what a button on a row says about the transfer the row is about.
    pub(in crate::ui) fn reply(&mut self, tab: TabId, id: u64, choice: usize) {
        let Some((index, reply)) = self.landing.get(&tab).and_then(|landing| {
            let arrival = landing.rows.values().find(|arrival| arrival.id == id)?;
            let (index, job) = self.app.jobs.find(id)?;
            let reply = *arrival.replies.get(choice)?;
            // A completed or retried job may have moved since this row was drawn.
            (self::arrival(index, job, Room::None).replies.get(choice) == Some(&reply))
                .then_some((index, reply))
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
