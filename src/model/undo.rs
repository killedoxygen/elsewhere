//! A window remembers the inverse of completed operations, never an intention.
//! Local copies return through the system Trash so Redo needs neither the
//! original file nor a live server. Nothing here permanently deletes a file.
use super::{Event, Model, Node, Remote};
use anyhow::{Context, Result};
use engine::{
    files::{self, Edit, bin},
    transfer::{Output, Version},
};
use explorer::Location;
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{Arc, OnceLock},
    time::Instant,
};

enum Step {
    Move(PathBuf, Version, PathBuf),
    Bin(PathBuf, Output),
    Restore(bin::Item),
}

impl Step {
    fn parents(&self, dirs: &mut HashSet<PathBuf>) {
        let path = match self {
            Self::Move(from, _, to) => {
                dirs.extend(from.parent().map(PathBuf::from));
                to
            }
            Self::Bin(path, _) => path,
            Self::Restore(item) => &item.path,
        };
        dirs.extend(path.parent().map(PathBuf::from));
    }
}

#[derive(Default)]
pub(super) struct Changes {
    label: &'static str,
    steps: Vec<Step>,
    group: Option<u64>,
}

impl Changes {
    pub(super) fn copy(path: PathBuf, output: Output, group: Option<u64>) -> Self {
        Self {
            label: "Copy",
            steps: vec![Step::Bin(path, output)],
            group,
        }
    }

    pub(super) async fn edit(
        &mut self,
        dir: &Location,
        remote: Option<&Remote>,
        op: Edit,
    ) -> Result<()> {
        let label = match op {
            Edit::NewFolder(_) => "New Folder",
            Edit::NewFile(_) => "New File",
            Edit::Rename(..) => "Rename",
            Edit::Take(_) => "Move",
            Edit::Delete(..) => "",
        };
        if let Some(files::Receipt {
            path,
            version,
            previous,
        }) = files::edit(dir, remote, op).await?
        {
            self.label = label;
            self.steps.push(match previous {
                Some(old) => Step::Move(path, version, old),
                None => {
                    let saved = Output::single(&path, version);
                    Step::Bin(path, saved)
                }
            });
        }
        Ok(())
    }

    fn replay(mut self, direction: Direction) -> Replay {
        let mut inverse = Changes {
            label: self.label,
            ..Self::default()
        };
        let mut parents = HashSet::new();
        for step in &self.steps {
            step.parents(&mut parents);
        }
        let error = self.apply(&mut inverse).err();
        Replay {
            direction,
            remaining: self,
            inverse,
            parents,
            error,
        }
    }

    fn apply(&mut self, inverse: &mut Self) -> Result<()> {
        // Check a whole copy before moving anything. Read the system Trash
        // just twice for the batch, even for thousands of selected files.
        if matches!(self.steps.last(), Some(Step::Bin(..))) {
            let mut paths = Vec::with_capacity(self.steps.len());
            for step in &self.steps {
                let Step::Bin(path, saved) = step else {
                    unreachable!()
                };
                saved.check(path)?;
                paths.push(path.clone());
            }
            let mut results = bin::put_many(&paths).into_iter();
            let mut error = Ok(());
            self.steps.retain(|_| match results.next().unwrap() {
                Ok(item) => {
                    inverse.steps.push(Step::Restore(item));
                    false
                }
                Err(e) => {
                    error = Err(e);
                    true
                }
            });
            return error;
        }
        while let Some(step) = self.steps.last() {
            match step {
                Step::Move(from, version, to) => {
                    version.check(from)?;
                    renamore::rename_exclusive(from, to).with_context(|| {
                        format!("Couldn’t move {} to {}", from.display(), to.display())
                    })?;
                    inverse
                        .steps
                        .push(Step::Move(to.clone(), version.clone(), from.clone()));
                    self.steps.pop();
                }
                Step::Restore(item) => {
                    bin::restore(item)?;
                    let path = item.path.clone();
                    self.steps.pop();
                    let tree =
                        Output::tree(&path).context("Restored, but couldn’t record the inverse")?;
                    inverse.steps.push(Step::Bin(path, tree));
                }
                Step::Bin(..) => unreachable!(),
            }
        }
        Ok(())
    }
}

enum Direction {
    Undo,
    Redo,
    PutBack(Box<bin::Item>),
}

pub(super) struct Replay {
    direction: Direction,
    remaining: Changes,
    inverse: Changes,
    parents: HashSet<PathBuf>,
    error: Option<anyhow::Error>,
}

#[derive(Default)]
pub struct History {
    undo: Vec<Changes>,
    redo: Vec<Changes>,
    running: bool,
    pending: usize,
    deferred: Vec<Changes>,
    pub offer: Option<(Instant, usize)>,
}

impl History {
    pub fn busy(&self) -> bool {
        self.running || self.pending != 0
    }

    pub fn label(&self, redo: bool) -> Option<&'static str> {
        if self.busy() {
            return None;
        }
        let stack = if redo { &self.redo } else { &self.undo };
        stack.last().map(|b| b.label)
    }

    pub(super) fn begin(&mut self) {
        self.pending += 1;
        self.offer = None;
    }

    pub(super) fn completed(&mut self, batch: Changes) {
        self.pending -= 1;
        self.record(batch);
    }

    pub(super) fn record(&mut self, mut batch: Changes) {
        if batch.steps.is_empty() {
            return;
        }
        if self.running {
            self.deferred.push(batch);
            return;
        }
        self.redo.clear();
        self.offer = matches!(batch.steps.first(), Some(Step::Restore(_)))
            .then(|| (Instant::now(), batch.steps.len()));
        // Each transfer has a worker. Consecutive completions of one paste
        // still belong to a single undo command.
        if batch.group.is_some()
            && let Some(last) = self.undo.last_mut()
            && last.group == batch.group
        {
            last.steps.append(&mut batch.steps);
            return;
        }
        if self.undo.len() >= 64 {
            self.undo.remove(0);
        }
        self.undo.push(batch);
    }
}

pub type Trash = Arc<OnceLock<Result<Vec<bin::Item>>>>;

impl Model {
    pub fn trash_items(&self) -> Trash {
        let items = Trash::default();
        let reply = items.clone();
        let wake = self.send.wake.clone();
        self.runtime.spawn_blocking(move || {
            let _ = reply.set(bin::list());
            let _ = wake.try_send(());
        });
        items
    }

    pub fn put_back(&mut self, item: bin::Item) {
        if !self.changes.busy() {
            // Putting back the last deletion is the same action as Undo.
            if self
                .changes
                .undo
                .last()
                .is_some_and(|b| matches!(b.steps.as_slice(), [Step::Restore(old)] if old == &item))
            {
                return self.undo(false);
            }
            self.replay(
                Changes {
                    label: "Put Back",
                    steps: vec![Step::Restore(item.clone())],
                    group: None,
                },
                Direction::PutBack(Box::new(item)),
            );
        }
    }

    pub fn undo(&mut self, redo: bool) {
        if self.changes.busy() {
            return;
        }
        let (stack, direction) = if redo {
            (&mut self.changes.redo, Direction::Redo)
        } else {
            (&mut self.changes.undo, Direction::Undo)
        };
        if let Some(batch) = stack.pop() {
            self.replay(batch, direction);
        } else {
            self.notice(if redo {
                "Nothing to redo."
            } else {
                "Nothing to undo."
            });
        }
    }

    fn replay(&mut self, batch: Changes, direction: Direction) {
        self.changes.running = true;
        self.changes.offer = None;
        let send = self.send.clone();
        self.runtime.spawn_blocking(move || {
            send.send(Event::Replayed(batch.replay(direction)));
        });
    }

    pub(super) fn replayed(&mut self, replay: Replay) {
        let Replay {
            direction,
            remaining,
            inverse,
            parents,
            error,
        } = replay;
        self.changes.running = false;
        for path in parents {
            self.folder_changed(&Node::Local(path));
        }
        let label = inverse.label;
        if let Direction::PutBack(item) = &direction {
            if remaining.steps.is_empty() {
                // A manual restore may consume one receipt from an older batch.
                self.changes.undo.retain_mut(|batch| {
                    batch
                        .steps
                        .retain(|s| !matches!(s, Step::Restore(old) if old == item.as_ref()));
                    !batch.steps.is_empty()
                });
            }
            self.changes.record(inverse);
        } else {
            let h = &mut self.changes;
            let (source, target) = if matches!(direction, Direction::Undo) {
                (&mut h.undo, &mut h.redo)
            } else {
                (&mut h.redo, &mut h.undo)
            };
            if !remaining.steps.is_empty() {
                source.push(remaining);
            }
            if !inverse.steps.is_empty() {
                target.push(inverse);
            }
        }
        for batch in std::mem::take(&mut self.changes.deferred) {
            self.changes.record(batch);
        }
        match error {
            Some(e) => self.notice(format!("{label} stopped. {e:#}")),
            None => self.notice(match direction {
                Direction::PutBack(_) => "Restored from Trash.".to_owned(),
                Direction::Undo => format!("Undid {label}."),
                Direction::Redo => format!("Redid {label}."),
            }),
        }
    }

    pub(super) fn trash(&mut self, paths: Vec<PathBuf>) {
        self.changes.begin();
        let send = self.send.clone();
        self.runtime.spawn_blocking(move || {
            let mut batch = Changes {
                label: "Move to Trash",
                ..Default::default()
            };
            let mut error = None;
            for result in bin::put_many(&paths) {
                match result {
                    Ok(item) => batch.steps.push(Step::Restore(item)),
                    Err(e) => error = Some(e),
                }
            }
            let parents: HashSet<_> = paths.iter().filter_map(|p| p.parent()).collect();
            for parent in parents {
                send.send(Event::Edited(Node::Local(parent.into()), Ok(())));
            }
            let done = batch.steps.len();
            send.send(Event::EditDone(batch));
            if let Some(e) = error {
                send.send(Event::Notice(format!(
                    "Confirmed {done} of {} in Trash. {e:#}",
                    paths.len()
                )));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::Duration};

    fn wait(app: &mut Model, ready: impl Fn(&History) -> bool) {
        let start = Instant::now();
        loop {
            app.update();
            if ready(&app.changes) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(8), "{:?}", app.notice);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn move_batch_round_trip_collision_and_divergence() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let other = root.join("other");
        fs::create_dir(&other)?;
        let mut app = Model::for_test();
        let names = ["a", "b"];
        for name in names {
            fs::write(root.join(name), name)?;
        }
        app.take_many(
            Node::Local(other.clone()),
            names.iter().map(|n| Location::Local(root.join(n))),
        );
        wait(&mut app, |h| h.label(false) == Some("Move"));
        fs::write(root.join("b"), "different")?;
        app.undo(false);
        wait(&mut app, |h| !h.running);
        assert_eq!(fs::read(root.join("b"))?, b"different");
        assert!(other.join("b").exists());
        fs::remove_file(root.join("b"))?;
        app.undo(false);
        wait(&mut app, |h| h.label(true) == Some("Move"));
        for name in names {
            assert!(root.join(name).exists());
        }
        app.undo(true);
        wait(&mut app, |h| !h.running);
        for name in names {
            assert!(other.join(name).exists());
        }
        app.undo(false);
        wait(&mut app, |h| !h.running);
        app.edit(
            Node::Local(root.into()),
            Edit::Rename("b".into(), "c".into()),
        );
        // The edit hasn't reported back yet. Undo must not reach past it.
        assert!(app.changes.busy());
        app.undo(false);
        wait(&mut app, |h| h.label(false) == Some("Rename"));
        assert_eq!(app.changes.label(true), None);
        app.undo(false);
        wait(&mut app, |h| !h.running);
        assert_eq!(fs::read(root.join("b"))?, b"b");
        Ok(())
    }

    #[test]
    fn undo_never_removes_an_edited_copy_or_new_child() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let folder = root.join("photos");
        fs::create_dir(&folder)?;
        fs::write(folder.join("photo"), b"old")?;
        let dest = root.join("copy");
        fs::create_dir(&dest)?;
        let mut app = Model::for_test();
        app.paste_into(
            vec![(Node::Local(folder), explorer::Kind::Folder)],
            Node::Local(dest.clone()),
            false,
        );
        wait(&mut app, |h| h.label(false) == Some("Copy"));
        let path = dest.join("photos");
        let Step::Bin(_, saved) = &app.changes.undo[0].steps[0] else {
            panic!()
        };
        saved.check(&path)?;
        fs::write(path.join("new"), b"unrelated")?;
        assert!(saved.check(&path).is_err());
        fs::remove_file(path.join("new"))?;
        fs::write(path.join("photo"), b"edited")?;
        assert!(saved.check(&path).is_err());
        app.undo(false);
        wait(&mut app, |h| !h.running);
        assert_eq!(fs::read(path.join("photo"))?, b"edited");
        Ok(())
    }
}
