//! One non-recursive watch per directory on screen, even across split panes.
//! Notifications are hints. Only a fresh listing can change what a tab shows.
use super::{Event, Location, Model, Nav, PaneId, Sender, Stage, TabId, events::Listed};
use notify::{EventKind, RecursiveMode, Watcher, event::ModifyKind};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{
    sync::{mpsc, watch},
    time::{self, MissedTickBehavior},
};

type Tabs = BTreeSet<TabId>;

#[derive(Default, Clone, PartialEq, Eq)]
struct Scope {
    local: HashMap<PathBuf, Vec<TabId>>,
    remote: Tabs,
}

#[derive(Default)]
pub(super) struct Live {
    scope: Option<watch::Sender<Scope>>,
    pub(super) pending: Tabs,
    reading: HashSet<(TabId, u64)>,
    hold: bool,
}

impl Model {
    pub fn recheck_local(&mut self) {
        if let Some(scope) = &self.live.scope {
            self.live
                .pending
                .extend(scope.borrow().local.values().flatten());
        }
    }

    pub fn observe_folders(
        &mut self,
        panes: impl Iterator<Item = PaneId>,
        active: bool,
        hold: bool,
        ejecting: Option<&Path>,
    ) {
        self.live.hold = hold;
        let mut scope = Scope::default();
        let mut pending = std::mem::take(&mut self.live.pending);
        for side in panes {
            let tab = self.folders.front(side);
            let id = tab.id;
            if self.stage(id) != Stage::Open
                || self
                    .search
                    .as_ref()
                    .is_some_and(|s| s.tab == id && !s.query.trim().is_empty())
            {
                continue;
            }
            if let Location::Local(root) = &tab.folder.path {
                if ejecting.is_some_and(|drive| root.starts_with(drive)) {
                    continue;
                }
                scope.local.entry(root.clone()).or_default().push(id);
                for at in tab.folder.shown_branches() {
                    if let Location::Local(path) = at
                        && !ejecting.is_some_and(|drive| path.starts_with(drive))
                    {
                        scope.local.entry(path).or_default().push(id);
                    }
                }
            } else if active {
                scope.remote.insert(id);
            } else {
                continue;
            }
            if pending.remove(&id) {
                let generation = tab.folder.generation;
                if hold || tab.folder.loading || !self.live.reading.insert((id, generation)) {
                    self.live.pending.insert(id);
                } else {
                    let read =
                        tab.read_folder(&self.pool, Nav::Refresh, tab.folder.path.clone(), None);
                    self.dispatch(async move { Event::Observed(id, generation, read.await) });
                }
            }
        }
        let current = self.live.scope.get_or_insert_with(|| {
            let (tx, rx) = watch::channel(Scope::default());
            self.runtime.spawn(monitor(rx, self.send.clone()));
            tx
        });
        if *current.borrow() != scope {
            current.send_replace(scope);
        }
    }

    pub(super) fn observed(&mut self, id: TabId, generation: u64, result: Listed) {
        self.live.reading.remove(&(id, generation));
        let Some(tab) = self.folders.tab_mut(id) else {
            return;
        };
        // Any explicit navigation or refresh supersedes a background read.
        if tab.folder.generation != generation {
            return;
        }
        if self.live.hold {
            self.live.pending.insert(id);
            return;
        }
        let listing = match result {
            Ok(listing) => listing,
            Err(error) => {
                if tab.is_here()
                    && error
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                {
                    let folder = &mut tab.folder;
                    folder.loaded(Nav::Refresh, folder.path.clone(), vec![]);
                    tab.ask.error = Some(format!("{error:#}"));
                }
                return;
            }
        };
        // Leave thumbnails, scroll position and current reads intact on an
        // unchanged poll. Tree branches can change even when their parent didn't.
        if listing.1.is_none() {
            tab.ask.error = None;
            tab.folder.install(Nav::Refresh, listing.0, None);
            return;
        }
        tab.folder.generation += 1;
        self.listed(id, generation + 1, Nav::Refresh, false, Ok(listing));
    }
}

async fn monitor(mut scope: watch::Receiver<Scope>, send: Sender) {
    let (tx, mut changes) = mpsc::channel(64);
    let mut watcher = notify::RecommendedWatcher::new(
        move |event: notify::Result<notify::Event>| {
            if !matches!(&event, Ok(e) if e.kind.is_access() && !e.need_rescan()) {
                let _ = tx.try_send(event);
            }
        },
        notify::Config::default().with_follow_symlinks(false),
    )
    .ok();
    let mut watched = HashSet::new();
    let mut current = Scope::default();
    let mut poll = time::interval(Duration::from_secs(30));
    let mut retry = time::interval(Duration::from_secs(3));
    poll.set_missed_tick_behavior(MissedTickBehavior::Skip);
    retry.set_missed_tick_behavior(MissedTickBehavior::Skip);
    poll.reset();
    loop {
        let mut dirty = Tabs::new();
        tokio::select! {
            // Release watched volumes promptly even under a sustained write.
            biased;
            result = scope.changed() => {
                if result.is_err() { return; }
                let next = scope.borrow_and_update().clone();
                if let Some(w) = &mut watcher {
                    watched.retain(|dir: &PathBuf| {
                        if next.local.contains_key(dir) { return true; }
                        let _ = w.unwatch(dir);
                        false
                    });
                }
                // Close the gap between opening a folder and registering its
                // watch, including when a background tab comes back into view.
                for (dir, ids) in &next.local {
                    if current.local.get(dir) != Some(ids) {
                        dirty.extend(ids);
                    }
                }
                current = next;
            }
            _ = poll.tick() => dirty.extend(&current.remote),
            _ = retry.tick(), if watched.len() != current.local.len() => (),
            Some(first) = changes.recv() => {
                // A fixed window bounds latency even during a continuous download.
                time::sleep(Duration::from_millis(150)).await;
                let count = changes.len();
                let mut all = count == changes.max_capacity();
                let batch = std::iter::from_fn(|| changes.try_recv().ok()).take(count);
                for event in std::iter::once(first).chain(batch) {
                    let Ok(e) = event else { all = true; continue };
                    all |= e.need_rescan() || e.paths.is_empty();
                    for path in e.paths {
                        let path = dunce::simplified(&path);
                        if matches!(e.kind, EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_)))
                            && watched.remove(path)
                            && let Some(w) = &mut watcher
                        {
                            let _ = w.unwatch(path);
                        }
                        for dir in path.ancestors().take(2) {
                            if let Some(ids) = current.local.get(dir) {
                                dirty.extend(ids);
                            }
                        }
                    }
                }
                if all {
                    dirty.extend(current.local.values().flatten());
                }
            }
        }
        // Watch limits and network mounts must not leave the UI frozen.
        if watched.len() != current.local.len() {
            for (dir, ids) in &current.local {
                if watched.contains(dir) {
                    continue;
                }
                if let Some(w) = &mut watcher
                    && w.watch(dir, RecursiveMode::NonRecursive).is_ok()
                {
                    watched.insert(dir.clone());
                }
                dirty.extend(ids);
            }
        }
        if !dirty.is_empty() {
            send.send(Event::Changed(dirty));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Axis, Place};
    use std::{fs, time::Instant};

    fn wait(app: &mut Model, hold: bool, condition: impl Fn(&Model) -> bool) {
        let start = Instant::now();
        loop {
            app.update();
            app.observe_folders(app.folders.panes().into_iter(), true, hold, None);
            if condition(app) {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "missing live update"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn one_watch_reconciles_both_panes_after_an_edit() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dunce::canonicalize(dir.path())?;
        fs::write(root.join("z"), "kept")?;
        let mut app = Model::for_test();
        let other = app.folders.split(PaneId::FIRST, Axis::Columns);
        app.folders.front_mut(other).place = Place::Here;
        for side in [PaneId::FIRST, other] {
            app.pane_mut(side).path = Location::Local(root.clone());
        }
        wait(&mut app, false, |app| {
            app.folders.fronts().all(|(_, t)| t.folder.rows() == 1)
        });
        assert_eq!(app.live.scope.as_ref().unwrap().borrow().local.len(), 1);
        app.pane_mut(other).select(0, false, false);
        fs::write(root.join("a"), "new")?;
        // Simulate holding a drop target or typing a name.
        wait(&mut app, true, |app| app.live.pending.len() == 2);
        assert_eq!(app.pane(other).rows(), 1);
        wait(&mut app, false, |app| {
            app.folders.fronts().all(|(_, t)| t.folder.rows() == 2)
        });
        let folder = app.pane(other);
        assert_eq!(folder.focus, Some(1));
        assert!(folder.selected.contains(&1));
        assert!(folder.scroll_to.is_none());
        assert!(folder.back.is_empty());
        fs::rename(root.join("a"), root.join("b"))?;
        wait(&mut app, false, |app| app.pane(other).find("b").is_some());
        fs::remove_file(root.join("b"))?;
        wait(&mut app, false, |app| app.pane(other).rows() == 1);
        assert_eq!(app.pane(other).focus, Some(0));
        #[cfg(unix)]
        {
            fs::rename(root.join("z"), root.join("renamed"))?;
            wait(&mut app, false, |app| {
                app.pane(other).find("renamed").is_some()
            });
            assert!(app.pane(other).selected.contains(&0));
        }
        Ok(())
    }

    #[test]
    fn a_late_listing_cannot_reverse_navigation() {
        let mut app = Model::for_test();
        let tab = app.folders.front_mut(PaneId::FIRST);
        let id = tab.id;
        let old = tab.folder.path.clone();
        let next = old.child("elsewhere");
        let listed = tab
            .folder
            .prepare(Nav::Refresh)
            .build(&old, vec![explorer::Entry::new("x", explorer::Kind::File)]);
        tab.folder.generation += 1;
        tab.folder.path = next.clone();
        app.observed(id, 0, Ok((old, listed, None, None)));
        assert_eq!(app.pane(PaneId::FIRST).path, next);
    }
}
