use crate::{
    files::{self, Edit, Entry, Kind, Location},
    hosts,
    pane::{Nav, Pane, Side},
    remote::Remote,
    tailscale::{self, Devices},
    transfer::{Direction, Progress, Transfer},
    ui::View,
};
use anyhow::{Context, Result};
use eframe::egui;
use std::path::PathBuf;
use std::sync::{Arc, atomic::Ordering::Relaxed, mpsc};
use std::time::{Duration, Instant};
use tokio::{runtime::Runtime, task::JoinHandle};

enum Event {
    Hosts(u64, Vec<hosts::Host>),
    Tailnet(Devices),
    Connected(u64, Result<(Arc<Remote>, Location, Vec<Entry>)>),
    Disconnected(std::sync::Weak<Remote>),
    Listed(Side, u64, Nav, Result<(Location, Vec<Entry>)>),
    Edited(Side, Location, Result<()>),
    Finished(Result<()>),
}

#[derive(Clone)]
struct Sender(egui::Context, mpsc::Sender<Event>);
impl Sender {
    fn send(&self, event: Event) {
        let _ = self.1.send(event);
        self.0.request_repaint();
    }
}

pub enum Status {
    Waiting,
    Running,
    Done,
    Failed(String),
    Canceled,
}
pub struct Job {
    pub task: Transfer,
    pub host: String,
    pub status: Status,
    pub progress: Arc<Progress>,
    pub started: Option<Instant>,
}

pub struct App {
    runtime: Runtime,
    send: Sender,
    events: mpsc::Receiver<Event>,
    pub local: Pane,
    pub remote: Pane,
    pub active: Side,
    pub hosts: Vec<hosts::Host>,
    pub devices: Devices,
    host_revision: u64,
    pub target: String,
    pub connection: Option<Arc<Remote>>,
    connecting: Option<JoinHandle<()>>,
    pub show_hidden: bool,
    pub jobs: Vec<Job>,
    pub view: View,
}

impl App {
    pub fn new(ctx: &egui::Context, start: Option<PathBuf>) -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        let (send, events) = mpsc::channel();
        let home = dirs::home_dir().unwrap_or(std::env::current_dir()?);
        let mut local = Pane::new(Location::Local(home));
        if let Some(path) = start {
            local.path = Location::Local(path);
        }
        let mut app = Self {
            runtime,
            send: Sender(ctx.clone(), send),
            events,
            local,
            remote: Pane::new(Location::Remote(".".into())),
            active: Side::Local,
            hosts: vec![],
            devices: Devices::Idle,
            host_revision: 0,
            target: String::new(),
            connection: None,
            connecting: None,
            jobs: vec![],
            show_hidden: false,
            view: View::new(ctx),
        };
        app.reload_hosts();
        app.refresh(Side::Local);
        Ok(app)
    }

    pub fn pane(&self, side: Side) -> &Pane {
        match side {
            Side::Local => &self.local,
            Side::Remote => &self.remote,
        }
    }
    pub fn pane_mut(&mut self, side: Side) -> &mut Pane {
        match side {
            Side::Local => &mut self.local,
            Side::Remote => &mut self.remote,
        }
    }

    pub fn reload_hosts(&mut self) {
        self.host_revision += 1;
        let revision = self.host_revision;
        let send = self.send.clone();
        self.runtime
            .spawn_blocking(move || send.send(Event::Hosts(revision, hosts::discover())));
    }

    pub fn reload_devices(&mut self) {
        if matches!(self.devices, Devices::Loading) {
            return;
        }
        self.devices = Devices::Loading;
        let send = self.send.clone();
        self.runtime.spawn(async move {
            let state = match tailscale::discover().await {
                Ok(list) => Devices::Ready(list),
                Err(err) => Devices::Failed(err.to_string()),
            };
            send.send(Event::Tailnet(state));
        });
    }

    pub fn busy(&self) -> bool {
        self.jobs
            .iter()
            .any(|j| matches!(j.status, Status::Running | Status::Waiting))
    }
    pub fn connecting(&self) -> bool {
        self.connecting.is_some()
    }
    pub fn disconnect(&mut self) -> bool {
        if self.busy() {
            self.notice("Finish or cancel transfers before disconnecting.");
            return false;
        }
        if let Some(handle) = self.connecting.take() {
            handle.abort();
        }
        self.connection = None;
        self.target.clear();
        self.clear_remote();
        true
    }

    fn clear_remote(&mut self) {
        let generation = self.remote.generation + 1;
        self.remote = Pane::new(Location::Remote(".".into()));
        self.remote.generation = generation;
        self.active = Side::Local;
        self.view.reset_connection();
    }

    pub fn connect(&mut self, target: String) {
        let target = target.trim().to_owned();
        if let Err(e) = hosts::Destination::parse(&target) {
            self.notice(e.to_string());
            return;
        }
        if !self.disconnect() {
            return;
        }
        self.view.connect_started = Some(Instant::now());
        self.target = target.clone();
        self.active = Side::Remote;
        let generation = self.remote.generation;
        let send = self.send.clone();
        self.connecting = Some(self.runtime.spawn(async move {
            let result = async {
                let (remote, exited) = Remote::connect(&target).await?;
                let (home, entries) = Location::Remote(".".into()).list(Some(&remote)).await?;
                Ok((Arc::new(remote), home, entries, exited))
            }
            .await;
            match result {
                Ok((remote, home, entries, exited)) => {
                    let session = Arc::downgrade(&remote);
                    send.send(Event::Connected(generation, Ok((remote, home, entries))));
                    if exited.await.is_ok() {
                        send.send(Event::Disconnected(session));
                    }
                }
                Err(e) => send.send(Event::Connected(generation, Err(e))),
            }
        }));
    }

    pub fn navigate(&mut self, side: Side, nav: Nav, dest: Location) {
        let conn = if side == Side::Remote {
            if self.connection.is_none() {
                return;
            }
            self.connection.clone()
        } else {
            None
        };
        let pane = self.pane_mut(side);
        pane.generation += 1;
        let generation = pane.generation;
        pane.loading = true;
        let send = self.send.clone();
        self.runtime.spawn(async move {
            let result = dest
                .list(conn.as_deref())
                .await
                .with_context(|| format!("Could not open {}", dest.label()));
            send.send(Event::Listed(side, generation, nav, result));
        });
    }

    pub fn refresh(&mut self, side: Side) {
        self.navigate(side, Nav::Refresh, self.pane(side).path.clone());
    }
    pub fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        self.local.filter(self.show_hidden);
        self.remote.filter(self.show_hidden);
    }
    pub fn history(&mut self, side: Side, nav: Nav) {
        let pane = self.pane(side);
        let path = match nav {
            Nav::Back => pane.back.last().cloned(),
            Nav::Forward => pane.forward.last().cloned(),
            _ => pane.path.parent(),
        };
        if let Some(path) = path {
            self.navigate(side, nav, path);
        }
    }
    pub fn open_row(&mut self, side: Side, row: usize) {
        let pane = self.pane(side);
        if row >= pane.visible.len() {
            return;
        }
        let entry = pane.at(row);
        let path = pane.path.child(&entry.name);
        match entry.kind {
            Kind::Folder | Kind::Link => self.navigate(side, Nav::Go, path),
            Kind::File => match path {
                Location::Local(file) => {
                    if let Err(err) = open::that_detached(file) {
                        self.notice(err.to_string());
                    }
                }
                Location::Remote(_) => {
                    self.remote.select(row, false, false);
                    self.enqueue(side);
                }
            },
            _ => self.notice("This file type cannot be opened."),
        }
    }

    pub fn edit(&mut self, side: Side, op: Edit) {
        let path = self.pane(side).path.clone();
        let conn = self.connection.clone();
        let send = self.send.clone();
        self.runtime.spawn(async move {
            let result = files::edit(&path, conn.as_deref(), op).await;
            send.send(Event::Edited(side, path, result));
        });
    }

    pub fn enqueue(&mut self, side: Side) {
        if self.connection.is_none() {
            return;
        }
        let (Location::Local(local), Location::Remote(remote)) =
            (&self.local.path, &self.remote.path)
        else {
            unreachable!()
        };
        let tasks = self
            .pane(side)
            .selection()
            .map(|e| Transfer {
                dir: if side == Side::Local {
                    Direction::Upload
                } else {
                    Direction::Download
                },
                local: local.clone(),
                remote: remote.clone(),
                name: e.name.clone(),
                kind: e.kind,
            })
            .collect::<Vec<_>>();
        self.add_tasks(tasks);
    }

    pub fn drop_paths(&mut self, paths: Vec<PathBuf>) {
        if self.connection.is_none() {
            self.notice("Connect to a host to upload files.");
            return;
        }
        let mut tasks = vec![];
        for path in paths {
            let (Some(parent), Some(name)) =
                (path.parent(), path.file_name().and_then(|n| n.to_str()))
            else {
                continue;
            };
            tasks.push(Transfer {
                dir: Direction::Upload,
                local: parent.to_owned(),
                remote: self.remote.path.label(),
                name: name.into(),
                kind: Kind::File,
            });
        }
        self.add_tasks(tasks);
    }

    fn add_tasks(&mut self, tasks: Vec<Transfer>) {
        for task in tasks {
            self.jobs.push(Job {
                task,
                host: self.target.clone(),
                status: Status::Waiting,
                progress: Arc::default(),
                started: None,
            });
        }
        self.start_next();
    }
    fn start_next(&mut self) {
        if self
            .jobs
            .iter()
            .any(|j| matches!(j.status, Status::Running))
        {
            return;
        }
        let Some(conn) = self.connection.clone() else {
            return;
        };
        let Some(job) = self
            .jobs
            .iter_mut()
            .find(|j| matches!(j.status, Status::Waiting))
        else {
            return;
        };
        job.status = Status::Running;
        job.started = Some(Instant::now());
        let progress = job.progress.clone();
        let task = job.task.clone();
        let send = self.send.clone();
        self.runtime.spawn(async move {
            send.send(Event::Finished(task.run(&conn, &progress).await));
        });
    }

    pub fn cancel(&mut self, index: usize) {
        let job = &mut self.jobs[index];
        job.progress.cancel.store(true, Relaxed);
        if matches!(job.status, Status::Waiting) {
            job.status = Status::Canceled;
        }
    }

    pub fn notice(&mut self, message: impl Into<String>) {
        self.view.notice = Some((message.into(), Instant::now()));
        self.send.0.request_repaint_after(Duration::from_secs(8));
    }

    fn finished(&mut self, result: Result<()>) {
        let Some(job) = self
            .jobs
            .iter_mut()
            .find(|j| matches!(j.status, Status::Running))
        else {
            return;
        };
        let side = if job.task.dir == Direction::Upload {
            Side::Remote
        } else {
            Side::Local
        };
        job.status = match result {
            Ok(()) => Status::Done,
            Err(_) if job.progress.cancel.load(Relaxed) => Status::Canceled,
            Err(err) => {
                self.view.transfers = true;
                Status::Failed(format!("{err:#}"))
            }
        };
        self.start_next();
        self.mark_changed(side);
    }

    fn mark_changed(&mut self, side: Side) {
        if self.pane(side).loading {
            self.pane_mut(side).dirty = true;
        } else {
            self.refresh(side);
        }
    }

    pub fn update(&mut self) {
        // Pick up external config edits without polling the file system at idle.
        if self
            .send
            .0
            .input(|i| i.events.contains(&egui::Event::WindowFocused(true)))
        {
            self.reload_hosts();
        }
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Tailnet(state) => self.devices = state,
                Event::Hosts(revision, hosts) if revision == self.host_revision => {
                    self.hosts = hosts
                }
                Event::Disconnected(session)
                    if self
                        .connection
                        .as_ref()
                        .is_some_and(|c| session.ptr_eq(&Arc::downgrade(c))) =>
                {
                    self.connection = None;
                    self.clear_remote();
                    for job in &mut self.jobs {
                        if matches!(job.status, Status::Waiting) {
                            job.status = Status::Failed("Connection lost".into());
                            self.view.transfers = true;
                        }
                    }
                    self.active = Side::Remote;
                    self.view.address.clone_from(&self.target);
                    self.view.connection_error =
                        Some(format!("Connection to {} closed.", self.target));
                }
                Event::Connected(generation, result)
                    if generation == self.remote.generation && self.connecting() =>
                {
                    self.connecting = None;
                    self.view.connect_started = None;
                    match result {
                        Ok((remote, home, entries)) => {
                            self.connection = Some(remote);
                            let generation = self.remote.generation;
                            self.remote = Pane::new(home.clone());
                            self.remote.generation = generation;
                            self.remote
                                .loaded(Nav::Refresh, home, entries, self.show_hidden);
                            self.active = Side::Remote;
                            self.view.reset_connection();
                            self.view.preferences.welcome_done();
                            self.view.folder_opened(Side::Remote);
                        }
                        Err(err) => {
                            self.view.address.clone_from(&self.target);
                            self.view.connection_error = Some(format!("{err:#}"));
                        }
                    }
                }
                Event::Listed(side, generation, nav, result)
                    if self.pane(side).generation == generation =>
                {
                    let hidden = self.show_hidden;
                    let pane = self.pane_mut(side);
                    pane.loading = false;
                    let dirty = std::mem::take(&mut pane.dirty);
                    match result {
                        Ok((path, entries)) => {
                            let changed = pane.path != path && !matches!(nav, Nav::Refresh);
                            pane.loaded(nav, path, entries, hidden);
                            if changed {
                                self.view.folder_opened(side);
                            }
                        }
                        Err(err) => self.notice(format!("{err:#}")),
                    }
                    if dirty {
                        self.refresh(side);
                    }
                }
                Event::Edited(side, path, result) => {
                    if let Err(err) = result {
                        self.notice(format!("{err:#}"));
                    } else if self.pane(side).path == path {
                        self.mark_changed(side);
                    }
                }
                Event::Finished(result) => self.finished(result),
                _ => (),
            }
        }
        if self.busy() {
            self.send
                .0
                .request_repaint_after(Duration::from_millis(100));
        }
    }
}
