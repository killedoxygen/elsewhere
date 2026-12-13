use super::*;
use tokio::task::JoinHandle;

pub(super) struct Attempt {
    pub id: u64,
    pub handle: JoinHandle<()>,
    pub request: Request,
}
pub(super) struct Opened {
    session: Arc<Remote>,
    home: Location,
    path: Location,
    entries: Vec<Entry>,
}
pub(super) struct Retry {
    tries: u8,
    next: Instant,
}

impl App {
    pub fn connect(&mut self, input: String) {
        match Request::parse(&input) {
            Ok(mut request) => {
                if request.path.is_none()
                    && self.pool.contains_key(&request.host)
                    && let Some(place) = self.visited.get(&request.host)
                {
                    request = place.route(false);
                }
                self.open_request(request, true)
            }
            Err(e) => {
                if self.connection.is_some() {
                    self.notice(e.to_string())
                } else {
                    self.view.connection_error = Some(e.to_string());
                    self.view.address = input;
                }
            }
        }
    }

    pub fn open_request(&mut self, request: Request, focus: bool) {
        let host = request.host.clone();
        if focus {
            self.cancel_open();
            self.opening = Some(host.clone());
            self.view.connect_started = Some(Instant::now());
            self.view.connection_error = None;
        }
        if let Some(prior) = self.attempts.remove(&host) {
            prior.handle.abort();
        }
        let id = fastrand::u64(..);
        let send = self.send.clone();
        let cached = self.pool.get(&host).cloned();
        let path = request.path.clone();
        let name = host.clone();
        let handle = self.runtime.spawn(async move {
            let result = async {
                let session = if let Some(existing) = cached {
                    existing
                } else {
                    let (conn, exited) = Remote::connect(&name).await?;
                    let session = Arc::new(conn);
                    let weak = Arc::downgrade(&session);
                    let tx = send.clone();
                    let key = name.clone();
                    tokio::spawn(async move {
                        if exited.await.is_ok() {
                            tx.send(Event::Lost(key, weak));
                        }
                    });
                    session
                };
                let home = Location::Remote(session.sftp.canonicalize(".").await?.to_string());
                let dest = path
                    .as_deref()
                    .map_or_else(|| home.clone(), |p| home.resolve(p, &home));
                let (path, entries) = dest.list(Some(&session)).await?;
                Ok(Opened {
                    session,
                    home,
                    path,
                    entries,
                })
            }
            .await;
            send.send(Event::Connected(name, id, result));
        });
        self.attempts.insert(
            host,
            Attempt {
                id,
                handle,
                request,
            },
        );
    }

    pub fn cancel_open(&mut self) {
        if let Some(host) = self.opening.take() {
            if let Some(attempt) = self.attempts.remove(&host) {
                attempt.handle.abort();
            }
            self.retries.remove(&host);
            self.view.address = host.clone();
            self.view.connect_started = None;
            self.pause_waiting(&host);
        }
    }
    pub fn disconnect(&mut self) -> bool {
        if self
            .jobs
            .iter()
            .any(|job| job.pending() && job.task.hosts().any(|h| h == self.target))
        {
            self.notice("Pause or finish transfers before disconnecting.");
            return false;
        }
        self.cancel_open();
        self.pool.remove(&self.target);
        self.retries.remove(&self.target);
        self.connection = None;
        self.target.clear();
        self.linked = None;
        self.clear_remote();
        if let Some(host) = self.pool.keys().next().cloned() {
            self.connect(host);
        }
        true
    }
    pub fn reconnect(&mut self) {
        let host = self.target.clone();
        if !self.pool.contains_key(&host) || !self.busy() {
            self.pool.remove(&host);
            self.connection = None;
            self.reopen(&host, true);
        } else {
            self.notice("Pause or finish transfers before reconnecting.");
        }
    }
    fn clear_remote(&mut self) {
        let generation = self.remote.generation + 1;
        self.remote = Pane::new(Location::Remote(".".into()));
        self.remote.generation = generation;
        self.active = Side::Local;
        self.view.reset_connection();
    }

    pub(super) fn opened(&mut self, host: String, id: u64, result: Result<Opened>) {
        if self.attempts.get(&host).is_none_or(|a| a.id != id) {
            return;
        }
        let request = self.attempts.remove(&host).unwrap().request;
        let focus = self.opening.as_ref() == Some(&host);
        if focus {
            self.opening = None;
            self.view.connect_started = None;
        }
        let opened = match result {
            Ok(o) => o,
            Err(error) => {
                let message = format!("{error:#}");
                if self.retries.contains_key(&host) {
                    self.schedule_retry(host.clone())
                } else {
                    self.pause_waiting(&host);
                }
                if focus && self.connection.is_none() {
                    self.view.address = request.address();
                    self.view.connection_error = Some(message);
                } else {
                    self.notice(message);
                }
                return;
            }
        };
        self.retries.remove(&host);
        self.pool.insert(host.clone(), opened.session.clone());
        if focus {
            self.clear_remote();
            self.target = host;
            self.connection = Some(opened.session);
            self.remote.home = opened.home;
            self.remote
                .loaded(Nav::Refresh, opened.path, opened.entries, self.show_hidden);
            self.active = Side::Remote;
            self.view.folder_opened(Side::Remote);
            self.view.preferences.welcome_done();
            self.linked = None;
            if let Some(local) = request.local {
                if request.linked {
                    self.linked = Some(Pair {
                        name: String::new(),
                        local: local.clone(),
                        host: self.target.clone(),
                        remote: self.remote.path.label(),
                    });
                }
                self.list(Side::Local, Nav::Go, Location::Local(local), false);
            }
            self.remember();
        }
        self.start_next();
        self.flush_edits();
    }
}
mod recovery;
