use super::*;
type Compared = Result<Box<(crate::workspace::compare::Plan, crate::ui::Table)>>;
type Listed = Result<(Location, Option<Box<Listing>>)>;
pub(super) enum Event {
    Hosts(u64, Vec<hosts::Host>),
    Tailnet(Devices),
    SignIn(u64, crate::remote::native::Challenge),
    Connected(String, u64, Result<Opened>),
    Lost(String, std::sync::Weak<Remote>),
    Listed(Side, u64, Nav, bool, Listed),
    Edited(Side, String, Location, Result<()>),
    Found(u64, Result<Vec<(Node, Kind)>>),
    Finished {
        index: usize,
        id: u64,
        result: Result<()>,
        stale: Vec<(String, std::sync::Weak<Remote>)>,
    },
    Compared(u64, Compared),
    Preview(u64, Result<crate::workspace::preview::Content>),
    OpenedEditor(Result<crate::workspace::editor::WorkingCopy>),
    Saved(u64, crate::transfer::Fingerprint),
    Exported(u64, Result<clipboard::Export>),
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
impl App {
    pub fn update(&mut self) {
        let mut finished = false;
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::SignIn(id, challenge) => {
                    if self.attempts.values().any(|attempt| attempt.id == id)
                        && !challenge.respond.is_closed()
                    {
                        self.sign_in.push_back((id, challenge));
                    }
                }
                Event::Hosts(id, list) => {
                    if id == self.host_revision {
                        self.hosts = list;
                        #[cfg(windows)]
                        self.hosts.extend(self.wsl_hosts.iter().cloned());
                    }
                }
                Event::Tailnet(devices) => self.devices = devices,
                Event::Connected(host, id, result) => self.opened(host, id, result),
                Event::Lost(host, session) => self.lost(host, session),
                Event::Preview(id, result) => self.ready(id, result),
                Event::OpenedEditor(result) => self.opened_editor(result),
                Event::Saved(id, hash) => self.saved(id, hash),
                Event::Exported(serial, result) => self.exported(serial, result),
                Event::Notice(message) => self.notice(message),
                Event::Compared(token, result) => {
                    if matches!(self.comparison, Comparison::Loading { token: t, .. } if token == t)
                    {
                        self.comparison = match result {
                            Ok(result) => {
                                let (plan, table) = *result;
                                self.view.table = table;
                                Comparison::Ready(plan)
                            }
                            Err(e) => Comparison::Error(format!("{e:#}")),
                        };
                    }
                }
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
                Event::Found(id, result) => {
                    if let Some(search) = self.search.as_mut().filter(|s| s.id == id) {
                        search.result = Some(result)
                    }
                }
                Event::Edited(side, owner, path, result) => {
                    if let Err(e) = result {
                        self.notice(format!("{e:#}"))
                    }
                    if (side == Side::Local || self.target == owner) && self.pane(side).path == path
                    {
                        self.mark_changed(side);
                    }
                }
                Event::Listed(side, generation, nav, follow, result) => {
                    if self.pane(side).generation != generation {
                        continue;
                    }
                    let pane = self.pane_mut(side);
                    pane.loading = false;
                    let reveal = pane.reveal.take();
                    let dirty = std::mem::take(&mut pane.dirty);
                    match result {
                        Ok((path, entries)) => {
                            let changed = pane.path != path && !matches!(nav, Nav::Refresh);
                            pane.install(nav, path, entries);
                            if let Some((request, name)) = reveal
                                && request == generation
                                && let Some(i) =
                                    (0..pane.visible.len()).find(|&i| pane.at(i).name == name)
                            {
                                pane.select(i, false, false);
                                pane.scroll_to = Some(i);
                            }
                            if changed {
                                self.view.folder_opened(side);
                            }
                            if follow {
                                self.follow(side);
                            }
                            self.remember();
                        }
                        Err(e) => self.notice(format!("{e:#}")),
                    }
                    if dirty {
                        self.refresh(side);
                    }
                }
            }
        }
        if finished {
            // Refill all available slots in one scan, after processing the batch.
            self.start_next();
        }
        self.flush_completions(finished);
        self.retry_due();
    }
}
