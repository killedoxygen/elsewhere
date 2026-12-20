//! What the workers report back, applied to the model in the order it arrived.
use super::*;
use sessions::Opened;

pub(super) type Listed = Result<(
    Location,
    Option<Box<Listing>>,
    Option<Vec<String>>,
    Option<PathBuf>,
)>;

pub(super) enum Event {
    CheckUpdates,
    Update(
        tokio::task::Id,
        updates::Update,
        Option<Vec<updates::Entry>>,
    ),
    MacSetup(updates::Setup),
    Hosts(u64, Vec<hosts::Host>),
    Tailnet(Devices),
    SignIn(u64, engine::remote::native::Challenge),
    Connected(String, u64, Result<Opened>),
    Lost(String, std::sync::Weak<Remote>),
    Listed(TabId, u64, Nav, bool, Listed),
    Changed(std::collections::BTreeSet<TabId>),
    Observed(TabId, u64, Listed),
    /// A folder beside the one in front was read, for a tree or a column.
    Branch(TabId, u64, Location, Result<Vec<explorer::Entry>, String>),
    Edited(Node, Result<()>),
    EditDone(undo::Changes),
    Copied(undo::Changes),
    Replayed(undo::Replay),
    /// A visible thumbnail or a negative cache entry.
    Picture(PictureId, Option<image::RgbaImage>),
    Found(u64, usize, Vec<Arc<folders::Hit>>),
    SearchFinished(u64, Result<()>),
    Finished {
        index: usize,
        id: u64,
        result: Result<()>,
        stale: Vec<(String, std::sync::Weak<Remote>)>,
    },
    Compared(u64, compare::Compared),
    Preview(u64, Result<engine::preview::Content>),
    PdfPage(u64, u32, Result<image::Frame>),
    OpenedEditor(Result<engine::editor::WorkingCopy>),
    Saved(u64, engine::transfer::Fingerprint),
    Exported(u64, Result<folders::Export>),
    DroppedFiles(tempfile::TempDir),
    Notice(String),
    #[cfg(windows)]
    Distributions(Vec<String>),
    #[cfg(windows)]
    Wsl(Result<Vec<hosts::Host>>),
}

#[derive(Clone)]
pub(super) struct Sender {
    pub events: mpsc::Sender<Event>,
    // A single outstanding wakeup is enough. The UI drains all events together.
    pub wake: async_channel::Sender<()>,
}

impl Sender {
    pub fn send(&self, event: Event) {
        let _ = self.events.send(event);
        let _ = self.wake.try_send(());
    }
    pub fn report(&self) -> impl Fn(String) + Send + 'static + use<> {
        let tx = self.clone();
        move |s| tx.send(Event::Notice(s))
    }
}

impl Model {
    /// Run one background operation and wake the window with its result.
    /// Keep the handle when a later user action can cancel the work.
    pub(super) fn dispatch(
        &self,
        work: impl Future<Output = Event> + Send + 'static,
    ) -> tokio::task::JoinHandle<()> {
        let send = self.send.clone();
        self.runtime.spawn(async move { send.send(work.await) })
    }

    pub fn update(&mut self) {
        let mut finished = false;
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::CheckUpdates => self.auto_check(),
                Event::Update(id, state, notes) => self.update_result(id, state, notes),
                Event::MacSetup(result) => self.updates.finish_setup(result),
                Event::SignIn(id, challenge) => {
                    if let Some(attempt) =
                        self.attempts.values_mut().find(|attempt| attempt.id == id)
                        && !challenge.respond.is_closed()
                    {
                        attempt.prompted = true;
                        self.sign_in.push_back((id, challenge));
                    }
                }
                Event::Hosts(id, list) => {
                    if id == self.host_revision {
                        self.hosts = list;
                        #[cfg(windows)]
                        self.hosts.extend(self.wsl_hosts.iter().cloned());
                        self.catalog.rebuild(&self.hosts);
                    }
                }
                Event::Tailnet(devices) => self.devices = devices,
                Event::Connected(host, id, result) => {
                    let active = self.folders.active;
                    self.opened(host, id, result);
                    if self.restoring.remove(&id) {
                        self.folders.focus(active);
                    }
                }
                Event::Lost(host, session) => self.lost(host, session),
                Event::Preview(id, result) => self.ready(id, result),
                Event::PdfPage(id, page, result) => self.pdf_ready(id, page, result),
                Event::OpenedEditor(result) => self.opened_editor(result),
                Event::Saved(id, hash) => self.saved(id, hash),
                Event::Exported(serial, result) => self.exported(serial, result),
                Event::DroppedFiles(directory) => self.dropped_files.push(directory),
                Event::Notice(message) => self.notice(message),
                Event::Compared(token, result) => self.compared(token, result),
                #[cfg(windows)]
                Event::Distributions(list) => self.distros = list,
                #[cfg(windows)]
                Event::Wsl(list) => match list {
                    Ok(aliases) => {
                        if aliases.is_empty() {
                            self.notice("No configured aliases in this distribution. Enter the host name to connect.");
                        }
                        self.wsl_hosts = aliases;
                        self.reload_hosts();
                    }
                    Err(e) => self.notice(e.to_string()),
                },
                Event::Finished {
                    index,
                    id,
                    result,
                    stale,
                } => {
                    let interrupted = !stale.is_empty();
                    for (host, session) in stale {
                        self.lost(host, session);
                    }
                    self.finished(index, id, result, interrupted);
                    finished = true;
                }
                Event::Found(id, scanned, hits) => {
                    if let Some(search) = self.search.as_mut().filter(|s| s.id == id) {
                        search.rows.extend(hits);
                        search.scanned = scanned;
                    }
                }
                Event::SearchFinished(id, result) => {
                    if let Some(search) = self.search.as_mut().filter(|s| s.id == id) {
                        search.result = Some(result)
                    }
                }
                Event::EditDone(batch) => self.changes.completed(batch),
                Event::Copied(batch) => self.changes.record(batch),
                Event::Replayed(outcome) => self.replayed(outcome),
                Event::Edited(folder, result) => {
                    if let Err(e) = result {
                        self.notice(format!("{e:#}"))
                    }
                    self.folder_changed(&folder);
                }
                Event::Picture(path, small) => self.pictured(path, small),
                Event::Branch(id, generation, at, result) => {
                    if let Some(tab) = self.folders.tab_mut(id)
                        && tab.folder.generation == generation
                    {
                        tab.folder.supply(at, result);
                    }
                }
                Event::Listed(id, generation, nav, follow, result) => {
                    self.listed(id, generation, nav, follow, result)
                }
                Event::Changed(tabs) => self.live.pending.extend(tabs),
                Event::Observed(id, generation, result) => self.observed(id, generation, result),
            }
        }
        if finished {
            // Refill all available slots in one scan, after processing the batch.
            self.start_next();
        }
        self.flush_completions(finished);
        self.retry_due(false);
        self.read_branches();
    }

    pub(super) fn listed(
        &mut self,
        id: TabId,
        generation: u64,
        nav: Nav,
        follow: bool,
        result: Listed,
    ) {
        let Some(tab) = self.folders.tab_mut(id) else {
            return;
        };
        if tab.folder.generation != generation {
            return;
        }
        let pane = &mut tab.folder;
        pane.loading = false;
        let reveal = pane.reveal.take();
        let dirty = std::mem::take(&mut pane.dirty);
        match result {
            Ok((path, entries, shortcuts, link)) => {
                let changed = pane.path != path && !matches!(nav, Nav::Refresh);
                pane.install(nav, path, entries);
                if let (Some(names), Place::Host(host)) = (shortcuts, &tab.place)
                    && let Some(home) = self.homes.get_mut(host)
                {
                    // Supersede any background read that is still in flight.
                    home.folders = Arc::new(std::sync::OnceLock::from(names));
                }
                if let Some((request, name)) = reveal
                    && request == generation
                    && let Some(i) = pane.find(&name)
                {
                    pane.select(i, false, false);
                    pane.scroll_to = Some(i);
                }
                tab.ask.error = None;
                tab.retreat = None;
                if let Some(host) = tab.host()
                    && !self.book.private
                {
                    self.visited
                        .insert(host.to_owned(), tab.folder.path.clone());
                }
                if changed {
                    tab.arrived_at();
                }
                // A pair that was asked for is joined once both of its folders are known.
                if let Some(local) = link
                    && let Some(host) = tab.host()
                {
                    self.linked = Some(Pair {
                        name: String::new(),
                        local,
                        host: host.to_owned(),
                        remote: tab.folder.path.label(),
                    });
                }
                if follow {
                    self.follow(id);
                }
            }
            // The folder was only remembered, and is no longer there: start from home.
            Err(_) if tab.retreat.is_some() => {
                let home = tab.retreat.take().expect("checked above");
                self.list(id, Nav::Go, home, false);
            }
            Err(e) => {
                let message = format!("{e:#}");
                // A folder that never showed anything says why where its files would be.
                if tab.folder.entries.is_empty() && tab.opened.is_none() {
                    tab.ask.error = Some(message);
                } else {
                    self.notice(message);
                }
            }
        }
        if dirty {
            self.refresh_tab(id);
        }
    }
}
