//! Reaching hosts. A session belongs to a host, not to a tab: any number of tabs can show
//! its folders, and transfers use it whether or not a tab does.
mod discovery;
mod recovery;

use super::*;
use engine::remote::native::{Answer as LoginAnswer, Challenge, LoginStopped};
use std::{
    cell::Cell,
    collections::{BTreeSet, HashSet},
    sync::OnceLock,
};
use tokio::task::JoinHandle;

/// Collect every affected host before asking to close any of the tabs.
#[derive(Clone)]
pub struct Closing {
    pub tabs: Vec<TabId>,
    pub hosts: Vec<String>,
}

pub(super) struct Attempt {
    pub id: u64,
    pub handle: JoinHandle<()>,
    /// A failed interactive login must not bring the prompt back on a timer.
    pub prompted: bool,
    /// Each waiting tab owns its request until login succeeds or is dropped.
    tabs: BTreeMap<TabId, Request>,
}

pub(super) struct Opened {
    session: Arc<Remote>,
    home: String,
}

/// One small set of shortcuts per session, shared by every tab on the host.
pub(super) struct Home {
    path: String,
    requested: Cell<bool>,
    pub(super) folders: Arc<OnceLock<Vec<String>>>,
}

impl Home {
    fn location(&self) -> Location {
        Location::Remote(self.path.clone())
    }
}

pub(super) fn home_folders(entries: &[explorer::Entry]) -> Vec<String> {
    let usual = ["Desktop", "Documents", "Downloads", "Pictures"];
    let mut names = std::collections::BTreeSet::new();
    for entry in entries {
        if entry.kind == Kind::Folder && !entry.hidden && entry.details.readable != Some(false) {
            let priority = usual
                .iter()
                .position(|&n| n == entry.name)
                .unwrap_or(usual.len());
            names.insert((priority, &entry.name));
            if names.len() > 5 {
                names.pop_last();
            }
        }
    }
    names.into_iter().map(|(_, name)| name.clone()).collect()
}

pub(super) struct Retry {
    since: Instant,
    delay: Duration,
}

impl Model {
    /// A deep link can skip Home entirely. Read it once when its shortcuts
    /// are needed, without delaying the requested folder or opening a session.
    pub fn home_places(&self, host: &str) -> Option<(&str, &[String])> {
        let home = self.homes.get(host)?;
        let path = &home.path;
        if let Some(names) = home.folders.get() {
            return Some((path, names));
        }
        let session = self.pool.get(host)?;
        if !home.requested.get() && !self.folders.on_host(host).any(|t| t.folder.loading) {
            home.requested.set(true);
            let session = session.clone();
            let folders = home.folders.clone();
            let wake = self.send.wake.clone();
            let path = path.clone();
            self.runtime.spawn(async move {
                if let Ok(entries) = engine::files::read_remote(&session, &path).await {
                    let _ = folders.set(home_folders(&entries));
                    let _ = wake.try_send(());
                }
            });
        }
        Some((path, &[]))
    }

    /// What a tab shows in place of files, or that it shows files.
    pub fn stage(&self, id: TabId) -> Stage {
        let Some(tab) = self.folders.tab(id) else {
            return Stage::Asking;
        };
        match &tab.place {
            Place::Here => Stage::Open,
            Place::Host(host) if self.pool.contains_key(host) => Stage::Open,
            Place::Host(_) => Stage::Lost,
            Place::Asking if self.opening(id).is_some() => Stage::Opening,
            Place::Asking => Stage::Asking,
        }
    }

    fn attempt(&self, id: TabId) -> Option<(&String, &Attempt)> {
        self.attempts
            .iter()
            .find(|(_, attempt)| attempt.tabs.contains_key(&id))
    }

    /// The host a tab is waiting for.
    pub fn opening(&self, id: TabId) -> Option<&str> {
        self.attempt(id).map(|(host, _)| host.as_str())
    }

    /// Whether anything is being reached, for a tab or for a transfer.
    pub fn connecting(&self) -> bool {
        !self.attempts.is_empty()
    }

    /// The question a host is asking before it lets this tab in.
    pub fn login(&self, id: TabId) -> Option<&Challenge> {
        let (_, attempt) = self.attempt(id)?;
        self.sign_in
            .iter()
            .find(|(asked_by, _)| *asked_by == attempt.id)
            .map(|(_, question)| question)
    }

    /// A question asked on behalf of no tab at all: a reconnect for a transfer.
    pub fn stray_login(&self) -> Option<&Challenge> {
        self.sign_in
            .iter()
            .find(|(asked_by, _)| {
                self.attempts
                    .values()
                    .any(|attempt| attempt.id == *asked_by && attempt.tabs.is_empty())
            })
            .map(|(_, question)| question)
    }

    /// Ignore stale file picker results, including a selection made for a
    /// previous login to the very same host.
    pub fn answer_login(&mut self, ticket: u64, answer: Option<LoginAnswer>) {
        let Some(at) = self.sign_in.iter().position(|(_, q)| q.id == ticket) else {
            return;
        };
        let (id, question) = self
            .sign_in
            .remove(at)
            .expect("the question was just found");
        if let Some(value) = answer {
            let _ = question.respond.send(value);
            return;
        }
        // Cancel only the attempt that asked this question. A reconnect
        // for another host can be waiting behind it.
        let Some(host) = self
            .attempts
            .iter()
            .find(|(_, a)| a.id == id)
            .map(|(host, _)| host.clone())
        else {
            return;
        };
        self.stop_attempt(&host);
    }

    fn remove_attempt(&mut self, host: &str) -> Option<Attempt> {
        let attempt = self.attempts.remove(host)?;
        self.sign_in.retain(|(id, _)| *id != attempt.id);
        Some(attempt)
    }

    /// Take a tab where the user typed.
    pub fn connect(&mut self, tab: TabId, input: String) {
        match Request::parse(&input) {
            Ok(request) => self.open_request(request, Some(tab)),
            Err(e) => {
                if let Some(tab) = self.folders.tab_mut(tab) {
                    tab.ask.error = Some(e.to_string());
                    tab.ask.address = input;
                }
            }
        }
    }

    /// Reuse an idle picker, including the welcome page. A pending
    /// connection keeps its own tab until it answers.
    fn tab_for_request(&mut self, side: PaneId) -> TabId {
        self.folders.focus(side);
        let front = self.folders.front(side);
        if !self.folders.empty() && front.place == Place::Asking && self.opening(front.id).is_none()
        {
            front.id
        } else {
            self.folders.open(side, Place::Asking)
        }
    }

    pub fn open_in(&mut self, side: PaneId, request: Request) {
        let tab = self.tab_for_request(side);
        self.open_request(request, Some(tab));
    }

    /// The picker can outlive a tab or be opened from a background tab.
    pub fn picked_folder(&mut self, id: TabId, path: PathBuf) {
        let Some(side) = self.folders.side_of(id) else {
            return;
        };
        let front = self.folders.front(side).id == id;
        if self.folders.tab(id).is_some_and(Tab::is_here) {
            if front {
                self.folders.focus(side);
            }
            self.list(id, Nav::Go, Location::Local(path), front);
        } else if front && self.stage(id) == Stage::Asking {
            self.close_comparison();
            self.open_here(side, path);
        }
    }

    /// A folder on this computer, in a tab of its own on one side.
    pub fn open_here(&mut self, side: PaneId, path: PathBuf) {
        let id = self.tab_for_request(side);
        self.settle(id, Place::Here);
        // A fresh tab has no previous visit to Home. Keep the requested
        // path visible and editable even if the first listing fails.
        self.folders.front_mut(side).folder.path = Location::Local(path);
        self.refresh_tab(id);
    }

    /// Turn a tab that was asking into one that lists.
    fn settle(&mut self, id: TabId, place: Place) {
        let home = match &place {
            Place::Host(host) => self.homes.get(host).map(Home::location),
            _ => dirs::home_dir().map(Location::Local),
        };
        let hidden = self.preferences.show_hidden;
        let folders_first = self.preferences.folders_first;
        let Some(tab) = self.folders.tab_mut(id) else {
            return;
        };
        tab.place = place;
        tab.ask = Ask::default();
        let generation = tab.folder.generation + 1;
        tab.folder = Folder::new(home.unwrap_or(Location::Remote(".".into())));
        tab.folder.generation = generation;
        tab.folder.show_hidden = hidden;
        tab.folder.folders_first = folders_first;
        self.preferences.welcome_done();
    }

    /// Reach a host, and show it in a tab if one asked. With no tab the session is opened
    /// for what is already waiting on it: transfers, and the tabs it was lost from.
    pub fn open_request(&mut self, request: Request, tab: Option<TabId>) {
        let tab = if tab == Some(0) && self.folders.empty() {
            Some(self.folders.open(self.folders.active, Place::Asking))
        } else {
            tab
        };
        let host = request.host.clone();
        if let Some(id) = tab {
            if self.folders.tab(id).is_none() {
                return;
            }
            if self.opening(id).is_some_and(|previous| previous != host) {
                self.cancel_open(id);
            }
        }
        // A pair names a folder on this computer for the other side.
        if let (Some(id), Some(local)) = (tab, &request.local) {
            let Some(source) = self.folders.side_of(id) else {
                return;
            };
            let side = self.folders.ensure_other(source);
            self.folders.focus(source);
            self.show_local(side, local.clone());
        }
        if self.pool.contains_key(&host) {
            if let Some(id) = tab {
                self.arrive(id, request);
            }
            return;
        }
        if let Some(id) = tab
            && let Some(tab) = self.folders.tab_mut(id)
        {
            // Keep the search and scroll position intact while the host answers.
            // Two tabs may share this connection but request different folders.
            tab.ask.error = None;
            tab.ask.details = false;
            tab.ask.started = Some(Instant::now());
        }
        let waiting = tab.map(|id| (id, request));
        if let Some(attempt) = self.attempts.get_mut(&host) {
            // Already on the way. Replace any previous request from this tab.
            attempt.tabs.extend(waiting);
            return;
        }
        let id = fastrand::u64(..);
        let send = self.send.clone();
        let system_ssh = self.preferences.system_ssh;
        let name = host.clone();
        let handle = self.runtime.spawn(async move {
            let result = async {
                let tx = send.clone();
                let prompt = Arc::new(move |challenge| tx.send(Event::SignIn(id, challenge)));
                let (conn, exited) = Remote::open(&name, system_ssh, prompt).await?;
                let session = Arc::new(conn);
                let weak = Arc::downgrade(&session);
                let tx = send.clone();
                let key = name.clone();
                tokio::spawn(async move {
                    if exited.await.is_ok() {
                        tx.send(Event::Lost(key, weak));
                    }
                });
                let home = session.home().await?;
                if let Err(e) = session.confirm_login().await {
                    send.send(Event::Notice(e.to_string()));
                }
                Ok(Opened { session, home })
            }
            .await;
            send.send(Event::Connected(name, id, result));
        });
        self.attempts.insert(
            host,
            Attempt {
                id,
                handle,
                prompted: false,
                tabs: waiting.into_iter().collect(),
            },
        );
    }

    /// Bring a folder on this computer to the front of one side, in the tab that already
    /// shows it if there is one.
    fn show_local(&mut self, side: PaneId, path: PathBuf) {
        let at = Location::Local(path.clone());
        let showing = self
            .folders
            .stack(side)
            .find(|tab| tab.is_here() && tab.folder.path == at)
            .map(|tab| tab.id);
        let active = self.folders.active;
        let front = self.folders.front(side);
        if let Some(id) = showing {
            self.folders.bring(id);
        } else if front.is_here() {
            self.list(front.id, Nav::Go, at, false);
        } else {
            self.open_here(side, path);
        }
        self.folders.focus(active);
    }

    /// A tab reaches a host whose session is open.
    fn arrive(&mut self, id: TabId, request: Request) {
        let host = request.host.as_str();
        self.settle(id, Place::Host(host.to_owned()));
        let Some(home) = self.homes.get(host).map(Home::location) else {
            return;
        };
        // Reopening a host can reuse this window’s position until it closes.
        let dest = match request.path.as_deref() {
            Some(path) => home.resolve(path, &home),
            None => match self.visited.get(host).filter(|at| *at != &home) {
                Some(at) => {
                    if let Some(tab) = self.folders.tab_mut(id) {
                        tab.retreat = Some(home);
                    }
                    at.clone()
                }
                None => home,
            },
        };
        let link = request.local.filter(|_| request.linked);
        self.list_with_link(id, Nav::Go, dest, false, link);
    }

    /// Stop waiting for a host on behalf of one tab.
    pub fn cancel_open(&mut self, tab: TabId) {
        let Some(host) = self.opening(tab).map(str::to_owned) else {
            return;
        };
        if let Some(tab) = self.folders.tab_mut(tab) {
            tab.ask.started = None;
        }
        let attempt = self.attempts.get_mut(&host).expect("the attempt was found");
        attempt.tabs.remove(&tab);
        if attempt.tabs.is_empty() && !self.retries.contains_key(&host) {
            self.stop_attempt(&host);
        }
    }

    fn stop_attempt(&mut self, host: &str) {
        if let Some(attempt) = self.remove_attempt(host) {
            attempt.handle.abort();
            for id in attempt.tabs.into_keys() {
                if let Some(tab) = self.folders.tab_mut(id) {
                    tab.ask.started = None;
                }
            }
        }
        self.retries.remove(host);
        self.pause_waiting(host);
    }

    pub fn forget_password(&self, account: String) {
        self.dispatch(async move {
            let result = engine::remote::vault::forget(account).await;
            Event::Notice(
                result
                    .map(|_| "Saved password removed.".into())
                    .unwrap_or_else(|e| e.to_string()),
            )
        });
    }

    /// How many transfers are still under way to or from a host.
    pub fn crossing(&self, host: &str) -> usize {
        self.jobs
            .group(Group::Active)
            .iter()
            .filter(|&i| self.jobs[i].task.hosts().any(|h| h == host))
            .count()
    }

    fn needs_session(&self, host: &str) -> bool {
        self.folders.on_host(host).next().is_some() || self.crossing(host) > 0
    }

    /// Close a host's session and every tab that shows it. What was crossing is paused and
    /// carries on from there next time.
    pub fn disconnect(&mut self, host: &str) {
        self.pause_host(host);
        self.stop_attempt(host);
        self.pool.remove(host);
        self.homes.remove(host);
        if self.linked.as_ref().is_some_and(|pair| pair.host == host) {
            self.linked = None;
        }
        let showing: Vec<TabId> = self.folders.on_host(host).map(|tab| tab.id).collect();
        if showing.iter().any(|&id| self.folders.is_front(id)) {
            self.close_comparison();
        }
        for id in showing {
            self.folders.close(id);
        }
    }

    pub fn closing(&self, tabs: Vec<TabId>) -> Closing {
        let closing: HashSet<_> = tabs.iter().copied().collect();
        let hosts: BTreeSet<_> = self
            .folders
            .iter()
            .filter(|tab| closing.contains(&tab.id))
            .filter_map(Tab::host)
            .collect();
        let hosts = hosts
            .into_iter()
            .filter(|host| {
                self.folders
                    .on_host(host)
                    .all(|tab| closing.contains(&tab.id))
                    && self.crossing(host) > 0
            })
            .map(str::to_owned)
            .collect();
        Closing { tabs, hosts }
    }

    pub fn close_tabs(&mut self, closing: Closing) {
        for id in closing.tabs {
            self.close_tab(id);
        }
        for host in closing.hosts {
            // A new tab may have reached this host while the prompt was open.
            if self.folders.on_host(&host).next().is_none() {
                self.disconnect(&host);
            }
        }
    }

    /// Close one tab. The session goes with the last tab that shows its host, unless
    /// something is still crossing.
    pub fn close_tab(&mut self, id: TabId) {
        if self.folders.is_front(id) {
            self.close_comparison();
        }
        self.cancel_open(id);
        if let Some(tab) = self.folders.close(id)
            && let Some(host) = tab.host()
            && !self.needs_session(host)
        {
            self.pool.remove(host);
            self.homes.remove(host);
            self.retries.remove(host);
            if self.attempts.get(host).is_some_and(|a| a.tabs.is_empty()) {
                self.stop_attempt(host);
            }
            if self.linked.as_ref().is_some_and(|pair| pair.host == host) {
                self.linked = None;
            }
        }
    }

    pub fn reconnect(&mut self, host: &str) {
        if self.pool.contains_key(host) && self.crossing(host) > 0 {
            self.notice("Pause or finish transfers before reconnecting.");
            return;
        }
        self.pool.remove(host);
        self.reopen(host);
    }

    pub(super) fn opened(&mut self, host: String, id: u64, result: Result<Opened>) {
        if self.attempts.get(&host).is_none_or(|a| a.id != id) {
            return;
        }
        let attempt = self
            .remove_attempt(&host)
            .expect("the attempt was just found");
        // Capture existing tabs before any new ones arrive on the same host.
        let back: Vec<_> = self.folders.on_host(&host).map(|t| t.id).collect();
        let waiting = !attempt.tabs.is_empty();
        if !waiting && back.is_empty() && self.crossing(&host) == 0 {
            self.retries.remove(&host);
            return;
        }
        let opened = match result {
            Ok(o) => o,
            Err(error) => {
                let message = format!("{error:#}");
                let stopped = attempt.prompted || error.is::<LoginStopped>();
                if waiting && !self.restoring.contains(&id) && !stopped {
                    self.catalog.outcome(&self.hosts, &host, Some(&message));
                }
                for (id, request) in attempt.tabs {
                    if let Some(tab) = self.folders.tab_mut(id) {
                        tab.ask.address = request.address();
                        tab.ask.cursor = None;
                        tab.ask.error = Some(message.clone());
                        tab.ask.started = None;
                    }
                }
                if !stopped && (self.retrying(&host) || (!waiting && !back.is_empty())) {
                    return self.schedule_retry(host);
                }
                self.retries.remove(&host);
                self.pause_waiting(&host);
                if !waiting && back.is_empty() {
                    return self.notice(message);
                }
                for id in back {
                    if let Some(tab) = self.folders.tab_mut(id) {
                        tab.ask.error = Some(message.clone());
                    }
                }
                return;
            }
        };
        self.retries.remove(&host);
        self.catalog.outcome(&self.hosts, &host, None);
        self.pool.insert(host.clone(), opened.session);
        self.homes.insert(
            host.clone(),
            Home {
                path: opened.home,
                folders: Default::default(),
                requested: Cell::new(false),
            },
        );
        // The user may already be typing in a different pane. Completing a
        // connection (including a restored tab) never moves keyboard focus.
        for (tab, request) in attempt.tabs {
            self.arrive(tab, request);
        }
        for id in back {
            if let Some(tab) = self.folders.tab_mut(id) {
                tab.folder.home = self.homes[&host].location();
                tab.ask.error = None;
            }
            self.refresh_tab(id);
        }
        self.start_next();
    }
}

#[test]
fn home_shortcuts_prefer_familiar_folders_and_skip_unavailable_entries() {
    use explorer::Entry;
    let names = [
        "0",
        "Pictures",
        "Downloads",
        ".cache",
        "A",
        "B",
        "Desktop",
        "A",
        "Z",
    ];
    let mut entries = names.map(|name| Entry::new(name, Kind::Folder)).to_vec();
    entries.push(Entry::new("Documents", Kind::File));
    entries[0].details.readable = Some(false);
    assert_eq!(
        home_folders(&entries),
        ["Desktop", "Downloads", "Pictures", "A", "B"]
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_picker_targets_its_original_local_tab_or_does_nothing() {
        let mut app = Model::for_test();
        let target = app.folders.front(PaneId::FIRST).id;
        let front = app.folders.open(PaneId::FIRST, Place::Here);
        app.picked_folder(target, std::env::temp_dir());
        assert!(app.folders.tab(target).unwrap().folder.loading);
        assert_eq!(app.folders.front(PaneId::FIRST).id, front);
        app.close_tab(target);
        app.picked_folder(target, std::env::temp_dir());
        assert!(!app.pane(PaneId::FIRST).loading);
    }

    #[test]
    fn closing_siblings_requires_one_decision_for_all_busy_hosts() {
        let mut app = Model::for_test();
        let side = PaneId::FIRST;
        let keep = app.folders.front(side).id;
        let idle = app.folders.open(side, Place::Here);
        let a = app.folders.open(side, Place::Host("a".into()));
        let b = app.folders.open(side, Place::Host("b".into()));
        let other_a = app.folders.open(side, Place::Host("a".into()));
        for host in ["a", "b"] {
            app.jobs.push(Job::new(Transfer::new(
                Node::Remote(host.into(), "/from".into()),
                Node::Local("to".into()),
                Kind::File,
            )));
        }
        assert_eq!(app.closing(vec![a, b]).hosts, ["b"]);
        let decision = app.closing(vec![a, b, idle, other_a]);
        assert_eq!(decision.hosts, ["a", "b"]);
        app.close_tabs(decision);
        assert_eq!(app.folders.count(side), 1);
        assert_eq!(app.folders.front(side).id, keep);
        assert!(
            app.jobs
                .iter()
                .all(|job| matches!(job.status, Status::Paused))
        );
    }
}
