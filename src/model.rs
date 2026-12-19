//! What the window knows and does. Nothing here draws.
pub mod catalog;
mod compare;
mod completion;
pub use completion::Suggestions;
mod editing;
mod events;
mod folders;
mod pairs;
mod persistence;
mod preferences;
mod rows;
mod sessions;
pub mod shortcuts;
mod tabs;
mod tiles;
pub use tiles::{Axis, Direction, PaneId, Tile};
mod transfers;
pub mod updates;

pub use compare::{Comparison, Line, Table};
pub use editing::EditSession;
pub use folders::{
    Ask, BatchEdit, Folders, Picture, PictureId, Place, Preview, Review, Search, Selection, Stage,
    Tab, TabId, Versions,
};
pub use preferences::Preferences;
pub use rows::Rows;
pub use transfers::{Answer, Batch, Group, Job, Jobs, Status, copy_name};

use crate::launch::Launch;
use anyhow::Result;
use engine::{
    Side,
    address::Request,
    book::{Book, Pair},
    hosts,
    remote::Remote,
    store,
    tailscale::Devices,
    transfer::{
        Bandwidth, Conflict, Engine, Node, PARALLEL_FILES, Policy, Pool, Progress, Transfer,
    },
};
use events::{Event, Sender};
use explorer::{
    Folder, Kind, Location,
    folder::{Listing, Nav},
};
use sessions::{Attempt, Retry};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, atomic::Ordering::Relaxed, mpsc},
    time::{Duration, Instant},
};
use tokio::{runtime::Runtime, sync::Semaphore};

pub struct Model {
    runtime: Runtime,
    send: Sender,
    events: mpsc::Receiver<Event>,
    pub folders: Folders,
    pub hosts: Vec<hosts::Host>,
    pub catalog: catalog::Catalog,
    #[cfg(windows)]
    pub distros: Vec<String>,
    #[cfg(windows)]
    pub wsl_hosts: Vec<hosts::Host>,
    pub devices: Devices,
    host_revision: u64,
    /// Every open session, by the name it was asked for.
    pub pool: Pool,
    /// Where each open session starts.
    homes: BTreeMap<String, sessions::Home>,
    /// The folder last shown on each host, so a tab that returns to one starts there.
    visited: BTreeMap<String, Location>,
    attempts: BTreeMap<String, Attempt>,
    sign_in: std::collections::VecDeque<(u64, engine::remote::native::Challenge)>,
    retries: BTreeMap<String, Retry>,
    pub book: Book,
    pub comparison: Comparison,
    pub preview: [Preview; 2],
    pub search: Option<Search>,
    /// Bounded thumbnail cache for the folders in view.
    pub pictures: folders::Pictures,
    clipboard: folders::Clipboard,
    /// Browsers may wait until form submission to open dropped files.
    dropped_files: Vec<tempfile::TempDir>,
    #[cfg(target_os = "linux")]
    wayland: folders::Wayland,
    pub edits: BTreeMap<u64, EditSession>,
    pub linked: Option<Pair>,
    pub jobs: Jobs,
    checkpoint: Option<Instant>,
    restoring: std::collections::HashSet<u64>,
    history: Option<store::Writer<persistence::Snapshot>>,
    slots: Arc<Semaphore>,
    file_limit: Arc<engine::transfer::FileLimit>,
    bandwidth: Option<Arc<Bandwidth>>,
    pub preferences: Preferences,
    pub updates: updates::Updates,
    /// A sentence to show for a few seconds.
    pub notice: Option<(String, Instant)>,
    /// What was last moved to the trash, while it can still be put back.
    pub binned: Vec<PathBuf>,
    /// The window is closing once what is being written has settled.
    pub quitting: bool,
}

impl Model {
    pub fn new(start: Launch, wake: async_channel::Sender<()>) -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(3)
            .enable_all()
            .build()?;
        let (send, events) = mpsc::channel();
        let send = Sender { events: send, wake };
        let home = dirs::home_dir().unwrap_or(std::env::current_dir()?);
        let explicit = start.folder.is_some() || start.remote.is_some() || start.error.is_some();
        let here = match start.folder {
            Some(path) => dunce::canonicalize(path)?,
            None => home.clone(),
        };
        let preferences = Preferences::load();
        let mut tabs = None;
        let (book, jobs, history) = persistence::open(&mut tabs, send.report());
        let mut app = Self {
            runtime,
            events,
            folders: Folders::new(Location::Local(home), Location::Local(here)),
            #[cfg(windows)]
            distros: vec![],
            #[cfg(windows)]
            wsl_hosts: vec![],
            hosts: vec![],
            catalog: Default::default(),
            devices: Devices::Idle,
            host_revision: 0,
            pool: Pool::new(),
            homes: BTreeMap::new(),
            visited: BTreeMap::new(),
            attempts: BTreeMap::new(),
            sign_in: Default::default(),
            retries: BTreeMap::new(),
            book,
            comparison: Comparison::Closed,
            preview: Default::default(),
            search: None,
            pictures: Default::default(),
            clipboard: Default::default(),
            dropped_files: Vec::new(),
            #[cfg(target_os = "linux")]
            wayland: Default::default(),
            edits: BTreeMap::new(),
            linked: None,
            restoring: Default::default(),
            history,
            jobs: jobs.into(),
            checkpoint: None,
            slots: Arc::new(Semaphore::new(PARALLEL_FILES)),
            file_limit: engine::transfer::FileLimit::new(preferences.max_files),
            bandwidth: Bandwidth::new(preferences.bandwidth_kib),
            preferences,
            updates: updates::Updates::new(),
            notice: None,
            binned: Vec::new(),
            quitting: false,
            send,
        };
        app.reload_hosts();
        app.start_updates();
        if app.preferences.tailnet {
            app.reload_devices();
        }
        if !explicit
            && app.preferences.reopen_tabs
            && let Some(tabs) = tabs
        {
            app.restore_tabs(tabs);
            return Ok(app);
        }
        let local = &mut app.folders.front_mut(PaneId::FIRST).folder;
        local.show_hidden = app.preferences.show_hidden;
        local.folders_first = app.preferences.folders_first;
        app.refresh(PaneId::FIRST);
        // An explicit connection (or a launch error to correct) needs a picker.
        if start.remote.is_some() || start.error.is_some() {
            let side = app.folders.split(PaneId::FIRST, Axis::Columns);
            let tab = app.folders.front_mut(side);
            tab.ask.error = start.error;
            let id = tab.id;
            if let Some(target) = start.remote {
                app.connect(id, target);
            }
        }
        Ok(app)
    }

    pub fn notice(&mut self, message: impl Into<String>) {
        self.notice = Some((message.into(), Instant::now()));
    }

    fn wake_after(&self, delay: Duration) {
        let wake = self.send.wake.clone();
        self.runtime.spawn(async move {
            tokio::time::sleep(delay).await;
            let _ = wake.try_send(());
        });
    }

    fn engine(&self) -> Engine {
        Engine {
            pool: self.pool.clone(),
            slots: self.slots.clone(),
        }
    }

    pub fn limit_files(&mut self, max: usize) {
        self.preferences.max_files = max;
        self.file_limit.set(max);
        self.preferences.save();
        self.start_next();
    }

    pub fn limit(&mut self, kib: u64) {
        self.bandwidth = Bandwidth::new(kib);
        self.preferences.bandwidth_kib = kib;
        self.preferences.save();
    }

    pub fn busy(&self) -> bool {
        !self.jobs.group(Group::Active).is_empty()
    }
}
