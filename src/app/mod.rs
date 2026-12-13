mod browser;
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
mod queue;
pub use queue::Batch;

use crate::{
    destination::{Launch, Request},
    files::{Entry, Kind, Location},
    hosts,
    pane::{Nav, Pane, Side},
    remote::Remote,
    tailscale::Devices,
    transfer::{Conflict, Engine, Node, PARALLEL_FILES, Policy, Pool, Progress, Transfer},
    ui::View,
    workspace::{Book, Pair, store},
};
use anyhow::Result;
use connections::{Attempt, Opened, Retry};
use eframe::egui;
use events::{Event, Sender};
pub use jobs::{Job, Status};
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
    retries: BTreeMap<String, Retry>,
    pub opening: Option<String>,
    pub book: Book,
    pub comparison: Comparison,
    pub preview: Preview,
    clipboard: clipboard::Clipboard,
    pub edits: BTreeMap<u64, editing::EditSession>,
    pub linked: Option<Pair>,
    book_writer: store::Writer<Book>,
    pub show_hidden: bool,
    pub jobs: Vec<Job>,
    history: store::Writer<Vec<Job>>,
    slots: Arc<Semaphore>,
    pub view: View,
}

impl App {
    pub fn new(ctx: &egui::Context, start: Launch) -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(3)
            .enable_all()
            .build()?;
        let (send, events) = mpsc::channel();
        let send = Sender(ctx.clone(), send);
        let home = dirs::home_dir().unwrap_or(std::env::current_dir()?);
        let mut local = Pane::new(Location::Local(home));
        if let Some(path) = start.folder {
            local.path = Location::Local(dunce::canonicalize(path)?);
        }
        let book: Book = store::load("places.json");
        let jobs = if book.private {
            vec![]
        } else {
            jobs::restore()
        };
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
            retries: BTreeMap::new(),
            opening: None,
            book,
            comparison: Comparison::Closed,
            preview: Preview::Closed,
            clipboard: clipboard::Clipboard::default(),
            edits: BTreeMap::new(),
            linked: None,
            book_writer: store::Writer::new("places.json", send.report()),
            history: store::Writer::new("transfers.json", send.report()),
            show_hidden: false,
            jobs,
            slots: Arc::new(Semaphore::new(PARALLEL_FILES)),
            view: View::new(ctx),
            send,
        };
        app.reload_hosts();
        app.refresh(Side::Local);
        app.view.connection_error = start.error;
        if let Some(target) = start.remote {
            app.connect(target);
        }
        Ok(app)
    }
    pub fn notice(&mut self, message: impl Into<String>) {
        self.view.notice = Some((message.into(), Instant::now()));
        self.send.0.request_repaint_after(Duration::from_secs(8));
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
    pub fn busy(&self) -> bool {
        self.jobs.iter().any(Job::pending)
    }
    pub fn connecting(&self) -> bool {
        self.opening.is_some()
    }
}
