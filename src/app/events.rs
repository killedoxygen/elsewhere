use super::*;
pub(super) enum Event {
    Hosts(u64, Vec<hosts::Host>),
    Tailnet(Devices),
    Connected(String, u64, Result<Opened>),
    Lost(String, std::sync::Weak<Remote>),
    Listed(Side, u64, Nav, bool, Result<(Location, Vec<Entry>)>),
    Edited(Side, String, Location, Result<()>),
    Finished(u64, Result<()>, Vec<(String, std::sync::Weak<Remote>)>),
    Compared(u64, Result<crate::workspace::compare::Plan>),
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
pub(super) struct Sender(pub egui::Context, pub mpsc::Sender<Event>);
impl Sender {
    pub fn send(&self, event: Event) {
        let _ = self.1.send(event);
        self.0.request_repaint();
    }
    pub fn report(&self) -> impl Fn(String) + Send + 'static + use<> {
        let tx = self.clone();
        move |s| tx.send(Event::Notice(s))
    }
}
impl App {
    pub fn update(&mut self) {
        if self
            .send
            .0
            .input(|i| i.events.contains(&egui::Event::WindowFocused(true)))
        {
            self.reload_hosts();
        }
        let mut finished = false;
        while let Ok(event) = self.events.try_recv() {
            match event {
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
                            Ok(plan) => Comparison::Ready(plan),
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
                Event::Finished(id, result, stale) => {
                    for (host, session) in stale {
                        self.lost(host, session);
                    }
                    self.finished(id, result);
                    finished = true;
                }
                Event::Edited(side, owner, path, result) => {
                    if let Err(e) = result {
                        self.notice(format!("{e:#}"))
                    } else if (side == Side::Local || self.target == owner)
                        && self.pane(side).path == path
                    {
                        self.mark_changed(side);
                    }
                }
                Event::Listed(side, generation, nav, follow, result) => {
                    if self.pane(side).generation != generation {
                        continue;
                    }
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
            self.save_jobs();
        }
        self.retry_due();
        if self.busy() {
            self.send
                .0
                .request_repaint_after(Duration::from_millis(100));
        }
    }
}
