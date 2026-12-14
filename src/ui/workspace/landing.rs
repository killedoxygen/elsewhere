//! Only work in flight belongs in a folder. Decisions live in Transfers even
//! when the underlying entry is filtered, off screen or on another host.
use super::*;
use crate::model::Job;
use engine::transfer::Node;
use explorer::{
    Entry,
    view::{Ghost, Mark},
};
use std::collections::hash_map::Entry as Slot;

#[derive(Default)]
pub(in crate::ui) struct Landing {
    rows: HashMap<String, Mark>,
    pub ghosts: Vec<Ghost>,
}

const WAITING_SHOWN: usize = 8;

impl Landing {
    pub(in crate::ui) fn at(&self, path: &str) -> Option<&Mark> {
        self.rows.get(path)
    }
}

fn verb(job: &Job) -> &'static str {
    match (job.task.from.host(), job.task.to.host()) {
        (None, Some(_)) => "Uploading",
        (Some(_), None) => "Downloading",
        _ => "Copying",
    }
}

fn progress(job: &Job) -> Option<Mark> {
    let mut mark = Mark::default();
    match job.status {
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
        _ => return None,
    }
    Some(mark)
}

impl Desktop {
    pub(in crate::ui) fn land(&mut self) {
        self.landing.clear();
        for side in [Side::Left, Side::Right] {
            let tab = self.app.folders.front(side);
            if !self.visible(side) || self.comparing() || self.searching(tab.id) {
                continue;
            }
            let Some(folder) = tab.node() else { continue };
            let incoming = self.app.jobs.incoming(&folder, WAITING_SHOWN);
            if incoming.is_empty() {
                continue;
            }
            let landing = self.landing.entry(tab.id).or_default();
            let pane = &tab.folder;
            // Running jobs follow waiting jobs in the index. Prefer their progress.
            for &index in incoming.iter().rev() {
                let job = &self.app.jobs[index];
                let Some(relative) = relative(&folder, &job.task.to) else {
                    continue;
                };
                let Slot::Vacant(slot) = landing.rows.entry(relative) else {
                    continue;
                };
                let Some(mark) = progress(job) else { continue };
                let listed = pane.displayed(slot.key()).is_some();
                let under = slot
                    .key()
                    .contains('/')
                    .then(|| job.task.to.parent().location());
                let name = job.task.to.name();
                let mark = slot.insert(mark);
                if listed || !pane.shows_arrival(under.as_ref(), name) {
                    continue;
                }
                let source = job.progress.source.get();
                landing.ghosts.push(Ghost {
                    id: job.task.id,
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
                    mark: mark.clone(),
                    under,
                });
            }
        }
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
