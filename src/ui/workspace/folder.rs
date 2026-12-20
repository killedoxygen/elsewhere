//! The window as the host of its folders: how each one looks this frame, what its rows
//! say beyond their listing, and what the user's intents mean here.
use super::*;
use crate::model::Selection;
use explorer::{
    Entry, Folder, Kind, Location,
    view::{Details, Empty, Ghost, Host, Intent, Key, Look, Mark, Mend, State},
};
use std::sync::Arc;

/// The ghost that is not a transfer: the row a new folder or file is being named in.
const NAMING: u64 = 0;

/// What a file across the seam says about the one with its name here.
fn twin_note(chosen: &Entry, here: &Entry) -> Option<&'static str> {
    if chosen.name != here.name {
        return None;
    }
    Some(if chosen.kind != here.kind {
        "a different kind here"
    } else if chosen.kind != Kind::File {
        "same name here"
    } else if let (Some(a), Some(b)) = (chosen.modified, here.modified)
        // SFTP servers can report only whole seconds for a copied timestamp.
        && a.max(b).duration_since(a.min(b)).unwrap_or_default().as_secs() > 0
    {
        if a < b { "newer here" } else { "older here" }
    } else if chosen.size != here.size {
        "a different size here"
    } else {
        // Equal metadata does not establish that the contents are the same.
        "same name here"
    })
}

impl Desktop {
    /// How many of the files chosen on `from` are already listed in the folder across.
    fn already_there(&self, from: PaneId) -> usize {
        let chosen = &self.app.pane(from);
        let Some(peer) = self.app.folders.other(from) else {
            return 0;
        };
        let there = self.app.pane(peer);
        // Looking each name up scans the folder; past a few of them the count is not worth it.
        if chosen.selected.len() > 64 || there.rows() > 20_000 {
            return 0;
        }
        chosen
            .selection()
            .filter(|entry| there.find(&entry.name).is_some())
            .count()
    }

    /// What the heading of a folder says when the other side has something chosen.
    fn matching_names(&self, side: PaneId) -> Option<String> {
        let from = self.app.folders.active;
        if side == from
            || !self.app.pane(side).selected.is_empty()
            || matches!(self.view.rail, Some((_, RailField::Path)))
            || self.view.naming.is_some()
        {
            return None;
        }
        self.send_verb(from)?;
        match self.already_there(from) {
            0 => None,
            1 => Some("1 matching name".to_owned()),
            n => Some(format!("{n} matching names")),
        }
    }

    pub(in crate::ui) fn clear_filter(&mut self, side: PaneId) {
        self.view.rail = None;
        self.view.rail_input.text.clear();
        self.apply(Action::Filter(side, String::new()));
    }

    /// Start typing the name of something new in the folder in front on one side. In a
    /// tree it goes into the opened folder the focus is on, or the one the focus is in.
    pub(in crate::ui) fn name_new(&mut self, side: PaneId, what: Named) {
        let tab = self.app.folders.front(side);
        let pane = &tab.folder;
        let within = pane
            .insertion_parent()
            .map(|row| pane.relative(row).into_owned())
            .unwrap_or_default();
        self.view.name(Naming {
            tab: tab.id,
            what,
            within,
            was: String::new(),
        });
    }

    /// Start typing a new name for a row, where the row is.
    pub(in crate::ui) fn rename(&mut self, side: PaneId, row: usize) {
        let tab = self.app.folders.front(side);
        let pane = &tab.folder;
        if row >= pane.rows() {
            return;
        }
        let within = pane
            .parent_row(row)
            .map(|parent| pane.relative(parent).into_owned())
            .unwrap_or_default();
        self.view.name(Naming {
            tab: tab.id,
            what: Named::Existing,
            within,
            was: pane.at(row).name.clone(),
        });
    }

    /// Stop naming, and make the change if a name was given.
    pub(in crate::ui) fn finish_naming(&mut self, keep: bool) {
        let Some(naming) = self.view.naming.take() else {
            return;
        };
        let name = self.view.name_input.text.trim().to_owned();
        if !keep || name.is_empty() {
            return;
        }
        let Some(root) = self.app.folders.tab(naming.tab).and_then(|tab| tab.node()) else {
            return;
        };
        let folder = if naming.within.is_empty() {
            Ok(root)
        } else {
            root.descend(&naming.within)
        };
        let folder = match folder {
            Ok(folder) => folder,
            Err(e) => return self.app.notice(e.to_string()),
        };
        use engine::files::Edit;
        let edit = match naming.what {
            Named::Existing if naming.was == name => return,
            Named::Existing => Edit::Rename(naming.was, name),
            Named::Folder => Edit::NewFolder(name),
            Named::File => Edit::NewFile(name),
        };
        self.apply(Action::Edit(folder, edit));
    }

    pub(in crate::ui) fn folder_look(
        &self,
        key: Key,
        side: PaneId,
        summary: Option<String>,
    ) -> Look {
        let tab = self.app.folders.tab(key);
        let prefs = &self.app.preferences;
        let comparing = self.comparing();
        let unobstructed = self.menu.is_none()
            && self.view.dialog.is_none()
            && self.shown_login().is_none()
            && (!self.view.transfers || self.view.shelf);
        Look {
            palette: self.palette,
            width: self.layout.rect(side).width,
            active: side == self.app.folders.active,
            focused_row: tab
                .filter(|t| t.id == self.app.folders.front(self.app.folders.active).id)
                .filter(|_| unobstructed && self.editing.is_none())
                .and_then(|t| t.folder.focus),
            local: tab.is_some_and(|tab| tab.is_here()),
            stale: self.app.stage(key) == Stage::Lost,
            name_hints: unobstructed && !self.view.corner_hovered,
            details: Details {
                widths: self.state(key).widths,
                size: true,
                modified: true,
                kind: prefs.kind_column,
                permissions: prefs.permissions_column,
            },
            summary_strong: summary.is_some() && !comparing,
            summary: summary.map(Into::into),
            fixed_order: comparing,
            opacity: self.motion.opacity(side),
            reduce_motion: prefs.reduce_motion,
        }
    }

    /// The items a prompt will act on: the selection of the folder in front on one side.
    pub(in crate::ui) fn chosen(&self, side: PaneId) -> Option<Arc<Selection>> {
        self.app
            .selected_items(side)
            .filter(|items| !items.names.is_empty())
    }
}

impl Host for Desktop {
    fn folder(&self, key: Key) -> Option<&Folder> {
        self.app.folders.tab(key).map(|tab| &tab.folder)
    }

    fn state(&self, key: Key) -> &State {
        self.states.get(&key).unwrap_or(&self.blank)
    }

    fn drop_name(&self, key: Key, onto: &view::Destination, from: Key) -> Option<String> {
        if !self.accepts_drop(key) || !self.accepts_drop(from) {
            return None;
        }
        let tab = self.app.folders.tab(key)?;
        Some(match onto {
            view::Destination::Folder => self.tab_name(tab),
            view::Destination::Path(path) if path.is_local() => path.leaf(),
            view::Destination::Path(path) => match tab.host() {
                Some(host) => format!(
                    "{} on {}",
                    path.leaf(),
                    words::paths::host_label(&self.app.book, host)
                ),
                None => path.leaf(),
            },
        })
    }

    #[cfg(target_os = "linux")]
    fn drag_report(&self) -> impl Fn(String) + Send + 'static + use<> {
        self.app.drag_report()
    }

    fn remote_drag_paths(
        &mut self,
        key: Key,
        items: &[(Location, Kind)],
    ) -> Option<explorer::view::RemoteDrag> {
        use explorer::view::RemoteDrag;
        #[cfg(target_os = "linux")]
        if self.wayland {
            return self.app.wayland_paths(key, items).map(RemoteDrag::Paths);
        }
        Some(RemoteDrag::Download(
            self.app.remote_drag_paths(key, items)?,
        ))
    }

    fn look(&self, key: Key) -> Look {
        let side = self.app.folders.side_of(key).unwrap_or(self.shown());
        let summary = if self.comparing() {
            self.comparison_summary(self.app.folders.side(side))
        } else {
            self.matching_names(side)
        };
        self.folder_look(key, side, summary)
    }

    fn mark(&self, key: Key, row: usize, entry: &Entry) -> Mark {
        let Some(tab) = self.app.folders.tab(key) else {
            return Mark::default();
        };
        let folder = &tab.folder;
        let relative = folder.relative(row);
        let mut mark = self
            .landing
            .get(&key)
            .and_then(|landing| landing.at(relative.as_ref()))
            .cloned()
            .unwrap_or_default();
        if let Some(naming) = &self.view.naming
            && naming.tab == key
            && naming.what == Named::Existing
            && naming.path() == relative.as_ref()
        {
            mark.field = Some(self.input.clone().into());
            return mark;
        }
        if let Some((_, landed)) = tab
            .arrivals
            .iter()
            .rev()
            .find(|(name, _)| name == &entry.name && folder.depth(row) == 0)
        {
            mark.flash = self.motion.arrival(*landed);
            mark.when = Some("Just now".into());
        }
        let cut = self.app.cut_files();
        if !cut.is_empty() && tab.row_node(row).is_some_and(|node| cut.contains(&node)) {
            mark.dim = true;
        }
        if mark.note.is_none() {
            if entry.details.readable == Some(false) || entry.details.target_exists == Some(false) {
                mark.note = Some(
                    if entry.details.readable == Some(false) {
                        "No permission"
                    } else {
                        "Broken link"
                    }
                    .into(),
                );
                mark.alarm = true;
                mark.dim = true;
                return mark;
            }
            let editing = (!self.app.edits.is_empty())
                .then(|| tab.row_node(row))
                .flatten();
            if let Some(session) = editing.and_then(|node| {
                self.app
                    .edits
                    .values()
                    .find(|session| session.copy.original == node)
            }) {
                mark.note = Some(
                    if session.pending_upload().is_some() {
                        "Saved in your editor"
                    } else {
                        "open in your editor"
                    }
                    .into(),
                );
            }
        }
        // A file chosen across the seam says how its twin here compares.
        let side = self.app.folders.side_of(key).unwrap_or(self.shown());
        let active = self.app.folders.active;
        if mark.note.is_none() && side != active && self.app.listing(active) {
            let chosen = self.app.pane(active);
            // Past a few chosen files the notes would cost more than they tell.
            if (1..=64).contains(&chosen.selected.len())
                && folder.depth(row) == 0
                && let Some(note) = chosen.selection().find_map(|other| twin_note(other, entry))
            {
                mark.note = Some(note.into());
            }
        }
        if entry.kind == Kind::File
            && let Location::Local(path) = folder.location(row)
        {
            mark.application = self.apps.opener(&path);
        }
        mark
    }

    fn picture(&self, key: Key, row: usize, entry: &Entry) -> Option<Arc<RenderImage>> {
        use crate::model::Picture;
        let tab = self.app.folders.tab(key)?;
        if entry.kind != Kind::File || !engine::preview::is_picture(&entry.name) {
            return None;
        }
        let file = tab.row_node(row)?;
        if entry.size > engine::preview::thumbnail_limit(&file) {
            return None;
        }
        let path = crate::model::PictureId {
            tab: key,
            generation: tab.folder.generation,
            file,
        };
        match self.app.pictures.get(&path) {
            Some(Picture::Ready(picture)) => Some(picture.clone()),
            Some(_) => None,
            None => {
                self.pictures_wanted.borrow_mut().push(path);
                None
            }
        }
    }

    fn ghosts(&self, key: Key) -> Vec<Ghost> {
        let mut ghosts = self
            .landing
            .get(&key)
            .map(|landing| landing.ghosts.clone())
            .unwrap_or_default();
        if let Some(naming) = &self.view.naming
            && naming.tab == key
            && naming.what != Named::Existing
            && let Some(tab) = self.app.folders.tab(key)
        {
            let kind = if naming.what == Named::Folder {
                Kind::Folder
            } else {
                Kind::File
            };
            ghosts.push(Ghost {
                id: NAMING,
                entry: Entry {
                    // Keep the editor visible even while typing a dotfile name.
                    hidden: false,
                    ..Entry::new(&self.view.name_input.text, kind)
                },
                mark: Mark {
                    field: Some(self.input.clone().into()),
                    ..Default::default()
                },
                under: (!naming.within.is_empty())
                    .then(|| tab.folder.path.descend(&naming.within).ok())
                    .flatten(),
            });
        }
        ghosts
    }

    fn empty(&self, key: Key) -> Option<Empty> {
        let tab = self.app.folders.tab(key)?;
        let folder = &tab.folder;
        let name = folder.path.leaf();
        if let Some(error) = tab.ask.error.as_ref().filter(|_| !folder.loading) {
            return Some(Empty {
                say: format!("{name} could not be read.").into(),
                qualify: error.clone().into(),
                mend: (!folder.back.is_empty()).then(|| "Go back".into()),
            });
        }
        (Empty::mend_for(folder) == Some(Mend::ClearFilter)).then(|| Empty {
            mend: Some(format!("Search {name} and its subfolders").into()),
            ..Empty::of(folder)
        })
    }

    fn act(&mut self, key: Key, intent: Intent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(side) = self.app.folders.side_of(key) else {
            return;
        };
        match intent {
            Intent::Drop {
                files,
                onto,
                moving,
            } => self.drop_files(key, files, onto, moving),
            _ if !self.app.folders.is_front(key) => (),
            Intent::Focus => {
                if self.view.naming.is_some() {
                    self.finish_naming(true);
                }
                self.focus.focus(w, cx);
                self.app.folders.focus(side);
            }
            Intent::Select { .. } | Intent::Deselect | Intent::Unfold { .. } => {
                if matches!(intent, Intent::Select { .. }) {
                    self.app.folders.focus(side);
                }
                if let Some(tab) = self.app.folders.tab_mut(key)
                    && explorer::view::apply(&mut tab.folder, &intent)
                {
                    self.app.read_branches();
                }
            }
            Intent::Resize(drag) => self.column_drag = Some(drag),
            Intent::Sort(column) => self.apply(Action::Sort(side, column)),
            Intent::Order { at } => {
                self.app.folders.focus(side);
                self.open_menu(Menu::Order(side), at)
            }
            Intent::Open(row) => self.apply(Action::Open(side, row)),
            Intent::Menu { row, at } => {
                self.app.folders.focus(side);
                self.open_menu(
                    match row {
                        Some(row) => Menu::File(side, row),
                        None => Menu::Folder(side),
                    },
                    at,
                );
            }
            Intent::Go { to, reveal } => self.apply(match reveal {
                Some(name) => Action::Reveal(side, to, name),
                None => Action::Navigate(side, to),
            }),
            Intent::Up => self.apply(Action::History(side, explorer::folder::Nav::Go)),
            Intent::Ghost(NAMING) => (),
            Intent::Ghost(id) => self.details(id),
            Intent::Mend => {
                let Some(tab) = self.app.folders.tab(key) else {
                    return;
                };
                let folder = &tab.folder;
                if tab.ask.error.is_some() && !folder.loading {
                    return self.apply(Action::History(side, explorer::folder::Nav::Back));
                }
                match Empty::mend_for(folder) {
                    Some(Mend::ClearFilter) => {
                        let pattern = format!("*{}*", folder.search);
                        self.clear_filter(side);
                        self.look_below(side, &pattern);
                    }
                    Some(Mend::ShowHidden) => self.apply(Action::ToggleHidden(side)),
                    None => (),
                }
            }
        }
    }
}
