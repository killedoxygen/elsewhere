use super::*;
use crate::remote::native::{Answer as LoginAnswer, Challenge, LoginStopped};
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
    entries: Option<Box<Listing>>,
}
pub(super) struct Retry {
    tries: u8,
    next: Instant,
}

impl App {
    pub fn login(&self) -> Option<&Challenge> {
        self.sign_in.front().map(|(_, question)| question)
    }

    /// Ignore stale file picker results, including a selection made for a
    /// previous login to the very same host.
    pub fn answer_login(&mut self, ticket: u64, answer: Option<LoginAnswer>) {
        let Some((id, question)) = self.sign_in.pop_front_if(|(_, q)| q.id == ticket) else {
            return;
        };
        if let Some(value) = answer {
            let _ = question.respond.send(value);
            return;
        }
        // Cancel only the attempt that asked this question. A reconnect
        // in another workspace can be waiting behind it.
        let Some(host) = self
            .attempts
            .values()
            .find(|a| a.id == id)
            .map(|a| a.request.host.clone())
        else {
            return;
        };
        if self.opening.as_ref() == Some(&host) {
            self.cancel_open();
        } else {
            self.stop_attempt(&host);
        }
    }

    fn remove_attempt(&mut self, host: &str) -> Option<Attempt> {
        let attempt = self.attempts.remove(host)?;
        self.sign_in.retain(|(id, _)| *id != attempt.id);
        Some(attempt)
    }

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
        if let Some(prior) = self.remove_attempt(&host) {
            prior.handle.abort();
        }
        let id = fastrand::u64(..);
        let send = self.send.clone();
        let system_ssh = self.view.preferences.system_ssh;
        let cached = self.pool.get(&host).cloned();
        let prepare = Prepare::fresh(self.remote.show_hidden);
        let path = request.path.clone();
        let name = host.clone();
        let handle = self.runtime.spawn(async move {
            let result = async {
                let session = if let Some(existing) = cached {
                    existing
                } else {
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
                    session
                };
                let canonical = session.home().await?;
                let home = Location::Remote(canonical.clone());
                let dest = path
                    .as_deref()
                    .map_or_else(|| home.clone(), |p| home.resolve(p, &home));
                let (path, entries) = if dest == home {
                    crate::files::canonical_listing(&session, canonical).await?
                } else {
                    crate::files::list(&dest, Some(&session)).await?
                };
                if let Err(e) = session.confirm_login().await {
                    send.send(Event::Notice(e.to_string()));
                }
                let (path, entries) = crate::files::prepare(prepare, path, entries).await?;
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
            self.view.address = self
                .attempts
                .get(&host)
                .map_or_else(|| host.clone(), |a| a.request.address());
            self.view.connect_started = None;
            self.stop_attempt(&host);
        }
    }
    fn stop_attempt(&mut self, host: &str) {
        if let Some(attempt) = self.remove_attempt(host) {
            attempt.handle.abort();
        }
        self.retries.remove(host);
        self.pause_waiting(host);
    }
    pub fn forget_password(&self, account: String) {
        let send = self.send.clone();
        self.runtime.spawn(async move {
            let result = crate::remote::vault::forget(account).await;
            send.send(Event::Notice(
                result
                    .map(|_| "Saved password removed.".into())
                    .unwrap_or_else(|e| e.to_string()),
            ));
        });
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
        self.close_comparison();
        let hidden = self.remote.show_hidden;
        let generation = self.remote.generation + 1;
        self.remote = Pane::new(Location::Remote(".".into()));
        self.remote.generation = generation;
        self.remote.show_hidden = hidden;
        self.active = Side::Local;
        self.view.reset_connection();
    }

    pub(super) fn opened(&mut self, host: String, id: u64, result: Result<Opened>) {
        if self.attempts.get(&host).is_none_or(|a| a.id != id) {
            return;
        }
        let request = self.remove_attempt(&host).unwrap().request;
        let focus = self.opening.as_ref() == Some(&host);
        if focus {
            self.opening = None;
            self.view.connect_started = None;
        }
        let opened = match result {
            Ok(o) => o,
            Err(error) => {
                let message = format!("{error:#}");
                if error.is::<LoginStopped>() {
                    self.retries.remove(&host);
                }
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
                .install(Nav::Refresh, opened.path, opened.entries);
            // Keep a selection made before sign-in ready for explicit upload.
            self.active = if request.local.is_none() && !self.local.selected.is_empty() {
                Side::Local
            } else {
                Side::Remote
            };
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
