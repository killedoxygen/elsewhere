//! Reading folders: going somewhere, coming back, opening what is listed.
use super::{Stage, TabId};
use crate::model::PaneId;
use crate::model::{Event, Model};
use anyhow::Context;
use engine::{files, transfer::Node};
use explorer::{Folder, Kind, Location, folder::Nav};

impl Model {
    /// The folder in front on one side.
    pub fn pane(&self, side: PaneId) -> &Folder {
        &self.folders.front(side).folder
    }

    pub fn pane_mut(&mut self, side: PaneId) -> &mut Folder {
        &mut self.folders.front_mut(side).folder
    }

    /// The folder in front, as transfers name it. A side that is still asking has none.
    pub fn node(&self, side: PaneId) -> Option<Node> {
        self.folders.front(side).node()
    }

    /// Whether the folder in front on this side is listing files.
    pub fn listing(&self, side: PaneId) -> bool {
        self.stage(self.folders.front(side).id) == Stage::Open
    }

    pub fn navigate(&mut self, side: PaneId, nav: Nav, dest: Location) {
        let id = self.folders.front(side).id;
        self.list(id, nav, dest, !matches!(nav, Nav::Refresh));
    }

    pub(in crate::model) fn list(&mut self, id: TabId, nav: Nav, dest: Location, follow: bool) {
        if !matches!(nav, Nav::Refresh) && self.folders.is_front(id) {
            self.close_comparison();
        }
        let Some(tab) = self.folders.tab(id) else {
            return;
        };
        let conn = match tab.host() {
            Some(host) => match self.pool.get(host) {
                Some(session) => Some(session.clone()),
                None => return,
            },
            None => None,
        };
        let tab = self.folders.tab_mut(id).expect("the tab was just found");
        let pane = &mut tab.folder;
        pane.generation += 1;
        let generation = pane.generation;
        pane.loading = true;
        let prepare = pane.prepare(nav);
        let send = self.send.clone();
        self.runtime.spawn(async move {
            let result = async {
                let (path, entries) = files::list(&dest, conn.as_deref()).await?;
                files::prepare(prepare, path, entries).await
            }
            .await
            .with_context(|| format!("Could not open {}", dest.label()));
            send.send(Event::Listed(id, generation, nav, follow, result));
        });
    }

    pub fn refresh(&mut self, side: PaneId) {
        self.navigate(side, Nav::Refresh, self.pane(side).path.clone());
    }

    pub(in crate::model) fn refresh_tab(&mut self, id: TabId) {
        if let Some(tab) = self.folders.tab(id) {
            let path = tab.folder.path.clone();
            self.list(id, Nav::Refresh, path, false);
        }
    }

    pub fn history(&mut self, side: PaneId, nav: Nav) {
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

    /// Remote files open in the built-in viewer. Only an explicit transfer
    /// command may write to a destination in another tab.
    pub fn open_row(&mut self, side: PaneId, row: usize) -> Option<Node> {
        let pane = self.pane(side);
        if row >= pane.rows() || !self.listing(side) {
            return None;
        }
        let entry = pane.at(row);
        let path = pane.location(row);
        match (entry.kind, path) {
            (Kind::File, Location::Remote(_)) => return self.preview(side, row),
            (Kind::File, Location::Local(file)) => self.open_local(file),
            (Kind::Folder | Kind::Link, path) => self.navigate(side, Nav::Go, path),
            _ => self.notice("This file type cannot be opened."),
        }
        None
    }

    /// Wait for the launcher's exit status off the UI thread. A detached
    /// launcher can start successfully but fail to find an associated app.
    pub fn open_local(&self, path: std::path::PathBuf) {
        let send = self.send.clone();
        std::thread::spawn(move || {
            if let Err(err) = open::that(&path) {
                let name = path
                    .file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy();
                send.send(Event::Notice(format!("Couldn’t open {name}. {err}")));
            }
        });
    }

    /// Read the folders a tree or a column layout shows beside the one in front.
    pub fn read_branches(&mut self) {
        for side in self.folders.panes() {
            if !self.listing(side) {
                continue;
            }
            let tab = self.folders.front_mut(side);
            let wanted = tab.folder.wanted();
            if wanted.is_empty() {
                continue;
            }
            let id = tab.id;
            let generation = tab.folder.generation;
            let conn = tab.host().and_then(|host| self.pool.get(host)).cloned();
            for at in wanted {
                let send = self.send.clone();
                let conn = conn.clone();
                self.runtime.spawn(async move {
                    let result = files::list(&at, conn.as_deref())
                        .await
                        .map(|(_, entries)| entries)
                        .map_err(|e| format!("{e:#}"));
                    send.send(Event::Branch(id, generation, at, result));
                });
            }
        }
    }

    /// Read one more folder beside the one in front, for a menu that lists it.
    pub fn read_beside(&mut self, side: PaneId, at: Location) {
        if !self.listing(side) {
            return;
        }
        let tab = self.folders.front_mut(side);
        if !tab.folder.want(at.clone()) {
            return;
        }
        let id = tab.id;
        let generation = tab.folder.generation;
        let conn = tab.host().and_then(|host| self.pool.get(host)).cloned();
        let send = self.send.clone();
        self.runtime.spawn(async move {
            let result = files::list(&at, conn.as_deref())
                .await
                .map(|(_, entries)| entries)
                .map_err(|e| format!("{e:#}"));
            send.send(Event::Branch(id, generation, at, result));
        });
    }

    pub(in crate::model) fn mark_changed(&mut self, id: TabId) {
        let Some(tab) = self.folders.tab_mut(id) else {
            return;
        };
        if tab.folder.loading {
            tab.folder.dirty = true;
        } else {
            self.refresh_tab(id);
        }
    }

    /// Every open tab showing this folder reads it again.
    pub(in crate::model) fn folder_changed(&mut self, folder: &Node) {
        let showing: Vec<TabId> = self
            .folders
            .iter()
            // A tree can be showing the folder under the one it is on.
            .filter(|tab| {
                tab.node()
                    .is_some_and(|shown| &shown == folder || folder.within(&shown))
            })
            .map(|tab| tab.id)
            .collect();
        for id in showing {
            self.mark_changed(id);
        }
    }
}
