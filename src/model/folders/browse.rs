//! Reading folders: going somewhere, coming back, opening what is listed.
use super::{Stage, Tab, TabId};
use crate::model::PaneId;
use crate::model::{Event, Model, events::Listed, sessions::home_folders};
use anyhow::Context;
use engine::{
    files,
    transfer::{Node, Pool},
};
use explorer::{Folder, Kind, Location, folder::Nav};

impl Tab {
    pub(in crate::model) fn read_folder(
        &self,
        pool: &Pool,
        nav: Nav,
        dest: Location,
        link: Option<std::path::PathBuf>,
    ) -> impl Future<Output = Listed> + Send + 'static + use<> {
        let conn = self.host().and_then(|host| pool.get(host)).cloned();
        let prepare = self.folder.prepare(nav);
        let home = conn.is_some().then(|| self.folder.home.clone());
        async move {
            async {
                let (path, entries) = files::list(&dest, conn.as_deref()).await?;
                let shortcuts = (home.as_ref() == Some(&path)).then(|| home_folders(&entries));
                let (path, listing) = files::prepare(prepare, path, entries).await?;
                anyhow::Ok((path, listing, shortcuts, link))
            }
            .await
            .with_context(|| format!("Could not open {}", dest.label()))
        }
    }
}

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
        self.list_with_link(id, nav, dest, follow, None);
    }

    pub(in crate::model) fn list_with_link(
        &mut self,
        id: TabId,
        nav: Nav,
        dest: Location,
        follow: bool,
        link: Option<std::path::PathBuf>,
    ) {
        if !matches!(nav, Nav::Refresh) && self.folders.is_front(id) {
            self.close_comparison();
        }
        let Some(tab) = self.folders.tab_mut(id) else {
            return;
        };
        if tab.host().is_some_and(|host| !self.pool.contains_key(host)) {
            return;
        }
        let pane = &mut tab.folder;
        pane.generation += 1;
        let generation = pane.generation;
        pane.loading = true;
        let read = tab.read_folder(&self.pool, nav, dest, link);
        self.dispatch(async move { Event::Listed(id, generation, nav, follow, read.await) });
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

    /// An ejected mount point may now be a writable folder on a different drive.
    /// Clear stale rows immediately, including tabs behind the one in front.
    pub fn volume_removed(&mut self, root: &std::path::Path) {
        let gone = |at: &Location| matches!(at, Location::Local(p) if p.starts_with(root));
        if self
            .search
            .as_ref()
            .is_some_and(|s| gone(&s.root.location()))
        {
            self.search = None;
        }
        if self
            .linked
            .as_ref()
            .is_some_and(|p| p.local.starts_with(root))
        {
            self.linked = None;
        }
        let mut reset = Vec::new();
        for tab in self.folders.iter_mut().filter(|tab| tab.is_here()) {
            let f = &mut tab.folder;
            f.back.retain(|p| !gone(p));
            f.forward.retain(|p| !gone(p));
            if gone(&f.path) {
                // A background transfer target must never silently become Home.
                tab.ticked = false;
                f.loaded(Nav::Refresh, f.home.clone(), Vec::new());
                reset.push(tab.id);
            }
        }
        for id in reset {
            if self.folders.is_front(id) {
                self.close_comparison();
            }
            self.refresh_tab(id);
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

    /// Use the same association for file hints, the chooser and ordinary Open.
    /// Asking GIO for content would classify an empty CSV as a zero-byte file.
    #[cfg(target_os = "linux")]
    pub fn file_type(path: &std::path::Path) -> Option<gio::glib::GString> {
        let (kind, uncertain) = gio::content_type_guess(Some(path), None);
        (!uncertain).then_some(kind)
    }

    pub fn open_local(&self, path: std::path::PathBuf) {
        self.open_using(path, |path| {
            #[cfg(target_os = "linux")]
            if path.is_file()
                && let Some(kind) = Self::file_type(path)
                && let Some(app) = gio::AppInfo::default_for_type(&kind, false)
            {
                use gio::prelude::AppInfoExt;
                app.launch(&[gio::File::for_path(path)], gio::AppLaunchContext::NONE)?;
                return Ok(());
            }
            Ok(open::that(path)?)
        })
    }

    /// Wait for the launcher's exit status off the UI thread. A detached
    /// launcher can start successfully but fail to find an associated app.
    pub fn open_using(
        &self,
        path: std::path::PathBuf,
        launch: impl FnOnce(&std::path::Path) -> anyhow::Result<()> + Send + 'static,
    ) {
        let send = self.send.clone();
        std::thread::spawn(move || {
            if let Err(err) = launch(&path) {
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
            for at in self.pane_mut(side).wanted() {
                self.read_branch(side, at);
            }
        }
    }

    /// Read one more folder beside the one in front, for a menu that lists it.
    pub fn read_beside(&mut self, side: PaneId, at: Location) {
        if self.listing(side) && self.pane_mut(side).want(at.clone()) {
            self.read_branch(side, at);
        }
    }

    fn read_branch(&self, side: PaneId, at: Location) {
        let tab = self.folders.front(side);
        let id = tab.id;
        let generation = tab.folder.generation;
        let conn = tab.host().and_then(|host| self.pool.get(host)).cloned();
        self.dispatch(async move {
            let result = files::list(&at, conn.as_deref())
                .await
                .map(|(_, entries)| entries)
                .map_err(|e| format!("{e:#}"));
            Event::Branch(id, generation, at, result)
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
            .filter(|tab| tab.node().is_some_and(|shown| folder.at_or_within(&shown)))
            .map(|tab| tab.id)
            .collect();
        for id in showing {
            self.mark_changed(id);
        }
    }
}
