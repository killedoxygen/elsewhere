//! What is on its way into the folders in front. A file in flight shows on its own row, in
//! the folder it is headed for: filling in, waiting its turn, or asking what to do.
use super::*;
mod description;
use crate::model::Answer;
use description::{Room, arrival};
use engine::transfer::Node;
use explorer::{
    Entry,
    view::{Ghost, Mark},
};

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
    pub id: u64,
    pub mark: Mark,
    pub replies: Vec<Reply>,
}

/// Everything heading into one folder.
#[derive(Default)]
pub(in crate::ui) struct Landing {
    /// By the path under the folder: a name, or several joined by slashes in a tree.
    rows: HashMap<String, u64>,
    arrivals: HashMap<u64, Arrival>,
    /// Rows outside the current view stay actionable without stealing scroll focus.
    pub pinned: Vec<Ghost>,
    /// The ones not listed yet, which get rows of their own.
    pub ghosts: Vec<Ghost>,
}

/// Waiting files past this many are counted in the heading, not drawn.
const WAITING_SHOWN: usize = 8;

impl Landing {
    pub(in crate::ui) fn at(&self, path: &str) -> Option<&Arrival> {
        self.arrivals.get(self.rows.get(path)?)
    }
}
impl Desktop {
    /// Work out, once a frame, what is heading into the folders in front.
    pub(in crate::ui) fn land(&mut self) {
        self.landing.clear();
        for side in [Side::Left, Side::Right] {
            let tab = self.app.folders.front(side);
            let Some(folder) = tab.node() else { continue };
            let incoming = self.app.jobs.incoming(&folder, WAITING_SHOWN);
            if incoming.is_empty() {
                continue;
            }
            let room = Room::of(self.layout.pane(side));
            let landing = self.landing.entry(tab.id).or_default();
            let pane = &tab.folder;
            let state = self.states.get(&tab.id).unwrap_or(&self.blank);
            let mut candidates = Vec::new();
            // The index puts conflicts last. One arrival can own the listed
            // row, but every other job keeps its own identity and controls.
            for &index in incoming.iter().rev() {
                let job = &self.app.jobs[index];
                let Some(relative) = relative(&folder, &job.task.to) else {
                    continue;
                };
                let arrival = arrival(job, room);
                let name = job.task.to.name();
                let under = relative
                    .contains('/')
                    .then(|| job.task.to.parent().location());
                let primary =
                    *landing.rows.entry(relative.clone()).or_insert(arrival.id) == arrival.id;
                let listed = primary.then(|| pane.displayed(&relative)).flatten();
                let visible =
                    primary && (listed.is_some() || pane.shows_arrival(under.as_ref(), name));
                let attention = !arrival.replies.is_empty() || arrival.mark.moving;
                let arrival = landing.arrivals.entry(arrival.id).or_insert(arrival);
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
                        ghost.mark.note = Some(format!("in {parent}").into());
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
            let shown = landing.arrivals.get(&id)?;
            let (index, job) = self.app.jobs.find(id)?;
            let reply = *shown.replies.get(choice)?;
            // A completed or retried job may have moved since this row was drawn.
            (arrival(job, Room::None).replies.get(choice) == Some(&reply)).then_some((index, reply))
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
