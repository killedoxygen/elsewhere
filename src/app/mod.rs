mod browser;
mod operations;
pub use operations::{BatchEdit, MAX_RESULTS, Search, Selection};
mod clipboard;
mod editing;
mod preview;
pub use preview::Preview;
mod comparison;
pub use comparison::Comparison;
mod connections;
mod discovery;
mod events;
mod jobs;
mod pairs;
mod persistence;
mod queue;
pub use queue::{Answer, Batch, copy_name};

use crate::{
    destination::{Launch, Request},
    files::{Kind, Location},
    hosts,
    pane::{Listing, Nav, Pane, Prepare, Side},
    remote::Remote,
    tailscale::Devices,
    transfer::{Conflict, Engine, Node, PARALLEL_FILES, Policy, Pool, Progress, Transfer},
    ui::View,
    workspace::{Book, Pair, store},
};
use anyhow::Result;
use connections::{Attempt, Opened, Retry};
use events::{Event, Sender};
pub use jobs::{Group, Job, Jobs, Status};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, atomic::Ordering::Relaxed, mpsc},
    time::{Duration, Instant},
};
use tokio::{runtime::Runtime, sync::Semaphore};

pub struct App {
    runtime: Runtime,
    send: Sender,
    events: mpsc::Receiver<Event>,
    pub local: Pane,
    pub remote: Pane,
    pub active: Side,
    pub hosts: Vec<hosts::Host>,
    #[cfg(windows)]
    pub distros: Vec<String>,
    #[cfg(windows)]
    pub wsl_hosts: Vec<hosts::Host>,
    pub devices: Devices,
    host_revision: u64,
    pub target: String,
    pub connection: Option<Arc<Remote>>,
    pub pool: Pool,
    pub visited: BTreeMap<String, Pair>,
    attempts: BTreeMap<String, Attempt>,
    sign_in: std::collections::VecDeque<(u64, crate::remote::native::Challenge)>,
    retries: BTreeMap<String, Retry>,
    pub opening: Option<String>,
    pub book: Book,
    pub comparison: Comparison,
    pub preview: [Preview; 2],
    pub search: Option<Search>,
    clipboard: clipboard::Clipboard,
    pub edits: BTreeMap<u64, editing::EditSession>,
    pub linked: Option<Pair>,
    pub jobs: Jobs,
    checkpoint: Option<Instant>,
    changed: [bool; 2],
    history: Option<store::Writer<persistence::Snapshot>>,
    slots: Arc<Semaphore>,
    bandwidth: Option<Arc<crate::transfer::Bandwidth>>,
    pub view: View,
}

impl App {
    pub fn new(start: Launch, wake: async_channel::Sender<()>) -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(3)
            .enable_all()
            .build()?;
        let (send, events) = mpsc::channel();
        let send = Sender { events: send, wake };
        let home = dirs::home_dir().unwrap_or(std::env::current_dir()?);
        let mut local = Pane::new(Location::Local(home));
        if let Some(path) = start.folder {
            local.path = Location::Local(dunce::canonicalize(path)?);
        }
        let (book, jobs, history) = persistence::open(send.report());
        let mut app = Self {
            runtime,
            events,
            local,
            remote: Pane::new(Location::Remote(".".into())),
            active: Side::Local,
            #[cfg(windows)]
            distros: vec![],
            #[cfg(windows)]
            wsl_hosts: vec![],
            hosts: vec![],
            devices: Devices::Idle,
            host_revision: 0,
            target: String::new(),
            connection: None,
            pool: Pool::new(),
            visited: BTreeMap::new(),
            attempts: BTreeMap::new(),
            sign_in: Default::default(),
            retries: BTreeMap::new(),
            opening: None,
            book,
            comparison: Comparison::Closed,
            preview: Default::default(),
            search: None,
            clipboard: clipboard::Clipboard::default(),
            edits: BTreeMap::new(),
            linked: None,
            history,
            jobs: jobs.into(),
            checkpoint: None,
            changed: [false; 2],
            slots: Arc::new(Semaphore::new(PARALLEL_FILES)),
            bandwidth: None,
            view: View::new(),
            send,
        };
        app.bandwidth = crate::transfer::Bandwidth::new(app.view.preferences.bandwidth_kib);
        app.reload_hosts();
        if app.view.preferences.tailnet {
            app.reload_devices();
        }
        app.refresh(Side::Local);
        app.view.connection_error = start.error;
        if let Some(target) = start.remote {
            app.connect(target);
        }
        Ok(app)
    }
    pub fn notice(&mut self, message: impl Into<String>) {
        self.view.notice = Some((message.into(), Instant::now()));
        self.wake_after(Duration::from_secs(6));
    }
    fn wake_after(&self, delay: Duration) {
        let wake = self.send.wake.clone();
        self.runtime.spawn(async move {
            tokio::time::sleep(delay).await;
            let _ = wake.try_send(());
        });
    }
    pub fn node(&self, side: Side) -> Node {
        Node::from_location(&self.pane(side).path, &self.target)
    }
    fn engine(&self) -> Engine {
        Engine {
            pool: self.pool.clone(),
            slots: self.slots.clone(),
        }
    }
    pub fn limit(&mut self, kib: u64) {
        self.bandwidth = crate::transfer::Bandwidth::new(kib);
        self.view.preferences.bandwidth_kib = kib;
        self.view.preferences.save();
    }
    pub fn busy(&self) -> bool {
        !self.jobs.group(Group::Active).is_empty()
    }
    pub fn connecting(&self) -> bool {
        self.opening.is_some()
    }
}
