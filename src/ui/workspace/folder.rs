//! The window as the host of its folders: how each one looks this frame, what its rows
//! say beyond their listing, and what the user's intents mean here.
use super::*;
use crate::model::Selection;
use engine::transfer::Node;
use explorer::{
    Entry, Folder, Kind,
    view::{Details, Empty, Ghost, Host, Intent, Key, Look, Mark, Mend, State, Target},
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
    fn already_there(&self, from: Side) -> usize {
        let chosen = &self.app.pane(from);
        let there = self.app.pane(from.opposite());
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
    fn would_arrive(&self, side: Side) -> Option<String> {
        let from = self.app.folders.active;
        if side == from || !self.app.listing(side) || !self.app.listing(from) || self.comparing() {
            return None;
        }
        let count = self.app.pane(from).selected.len();
        if count == 0 {
            return None;
        }
        Some(match self.already_there(from) {
            0 => format!("{count} would arrive"),
            1 => format!("{count} would arrive, 1 is already here"),
            n => format!("{count} would arrive, {n} are already here"),
        })
    }

    /// The node of a row, in the folder in front of a tab.
    pub(in crate::ui) fn node_of(&self, tab: TabId, row: usize) -> Option<Node> {
        let tab = self.app.folders.tab(tab)?;
        (row < tab.folder.rows())
            .then(|| Node::from_location(&tab.folder.location(row), tab.host().unwrap_or_default()))
    }

    fn edit_answer(&mut self, id: u64, choice: usize) {
        match choice {
            0 => self.app.discard_edit(id),
            1 => self.app.upload_edit(id),
            _ => (),
        }
    }

    pub(in crate::ui) fn clear_filter(&mut self, side: Side) {
        self.view.filter = None;
        self.view.filter_text.clear();
        self.apply(Action::Filter(side, String::new()));
    }

    /// Start typing the name of something new in the folder in front on one side. In a
    /// tree it goes into the opened folder the focus is on, or the one the focus is in.
    pub(in crate::ui) fn name_new(&mut self, side: Side, what: Named) {
        let tab = self.app.folders.front(side);
        let pane = &tab.folder;
        let within = pane
            .focus
            .filter(|&row| row < pane.rows())
            .and_then(|row| match pane.unfolded(row) {
                Some(true) => Some(row),
                _ => pane.parent_row(row),
            })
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
    pub(in crate::ui) fn rename(&mut self, side: Side, row: usize) {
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
        let name = self.view.name_text.trim().to_owned();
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

    /// The items a prompt will act on: the selection of the folder in front on one side.
    pub(in crate::ui) fn chosen(&self, side: Side) -> Option<Arc<Selection>> {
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

    fn look(&self, key: Key) -> Look {
        let side = self.app.folders.side_of(key).unwrap_or(Side::Left);
        let tab = self.app.folders.tab(key);
        let prefs = &self.app.preferences;
        let opened = tab.and_then(|tab| tab.opened);
        let rows = tab.map_or(0, |tab| tab.folder.rows());
        let comparing = self.comparing();
        let summary = if comparing {
            self.comparison_summary(side)
        } else {
            self.would_arrive(side)
        };
        Look {
            palette: self.palette,
            width: self.layout.pane(side),
            active: side == self.app.folders.active,
            local: tab.is_some_and(|tab| tab.is_here()),
            stale: self.app.stage(key) == Stage::Lost,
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
            opacity: if prefs.reduce_motion || rows > 2000 {
                1.
            } else {
                opened.map_or(1., |t| {
                    0.72 + 0.28 * (t.elapsed().as_secs_f32() / 0.1).min(1.)
                })
            },
            reduce_motion: prefs.reduce_motion,
        }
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
            .and_then(|landing| landing.rows.get(relative.as_ref()))
            .map(|arrival| arrival.mark.clone())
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
            mark.flash = (1. - landed.elapsed().as_secs_f32() / 0.65).max(0.).powi(2);
            mark.when = Some("Just now".into());
        }
        if !self.view.cut.is_empty()
            && self
                .node_of(key, row)
                .is_some_and(|node| self.view.cut.contains(&node))
        {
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
                .then(|| self.node_of(key, row))
                .flatten();
            if let Some(session) = editing.and_then(|node| {
                self.app
                    .edits
                    .values()
                    .find(|session| session.copy.original == node)
            }) {
                mark.note = Some(
                    if session.pending.is_some() && session.uploading.is_none() {
                        mark.answers = vec!["Discard".into(), "Upload changes".into()];
                        "Saved in your editor"
                    } else {
                        "open in your editor"
                    }
                    .into(),
                );
            }
        }
        // A file chosen across the seam says how its twin here compares.
        let side = self.app.folders.side_of(key).unwrap_or(Side::Left);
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
        mark
    }

    fn picture(&self, key: Key, row: usize, entry: &Entry) -> Option<Arc<RenderImage>> {
        use crate::model::Picture;
        let tab = self.app.folders.tab(key)?;
        if entry.kind != Kind::File || !engine::preview::is_picture(&entry.name) {
            return None;
        }
        let file = self.node_of(key, row)?;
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

    fn asking(&self, key: Key) -> Vec<Ghost> {
        let mut asking = self
            .landing
            .get(&key)
            .map(|landing| landing.asking.clone())
            .unwrap_or_default();
        let Some(tab) = self.app.folders.tab(key) else {
            return asking;
        };
        for (&id, edit) in &self.app.edits {
            if edit.pending.is_none() || edit.uploading.is_some() {
                continue;
            }
            let Some(row) = tab.folder.find(edit.copy.original.name()) else {
                continue;
            };
            if self.node_of(key, row).as_ref() != Some(&edit.copy.original) {
                continue;
            }
            let entry = tab.folder.at(row);
            let mark = self.mark(key, row, entry);
            if !mark.answers.is_empty() && !asking.iter().any(|g| g.entry.name == entry.name) {
                asking.push(Ghost {
                    id,
                    entry: entry.clone(),
                    mark,
                    under: None,
                });
            }
        }
        asking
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
            ghosts.push(Ghost {
                id: NAMING,
                entry: Entry {
                    hidden: false,
                    name: self.view.name_text.clone(),
                    kind: if naming.what == Named::Folder {
                        Kind::Folder
                    } else {
                        Kind::File
                    },
                    size: 0,
                    modified: None,
                    target: None,
                    details: Default::default(),
                    permissions: None,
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
        match Empty::mend_for(folder) {
            Some(Mend::ClearFilter) => Some(Empty {
                say: format!("Nothing in {name} has “{}” in its name.", folder.search).into(),
                qualify: "".into(),
                mend: Some(format!("Look below {name}").into()),
            }),
            None if !folder.loading => {
                let across = self
                    .app
                    .folders
                    .side_of(key)
                    .is_some_and(|side| self.app.listing(side.opposite()));
                Some(Empty {
                    say: format!("Nothing is in {name} yet.").into(),
                    qualify: if across {
                        "Drop files here, or select some across the seam and press the arrow."
                    } else {
                        "Drop files here."
                    }
                    .into(),
                    mend: None,
                })
            }
            _ => None,
        }
    }

    fn act(&mut self, key: Key, intent: Intent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(side) = self.app.folders.side_of(key) else {
            return;
        };
        if !self.app.folders.is_front(key) {
            return;
        }
        match intent {
            Intent::Focus => {
                if self.view.naming.is_some() {
                    self.finish_naming(true);
                }
                self.focus.focus(w, cx);
                self.app.folders.active = side;
            }
            Intent::Select { .. } | Intent::Deselect | Intent::Unfold { .. } => {
                if matches!(intent, Intent::Select { .. }) {
                    self.app.folders.active = side;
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
                self.app.folders.active = side;
                self.open_menu(Menu::Order(side), at)
            }
            Intent::Open(row) => self.apply(Action::Open(side, row)),
            Intent::Menu { row, at } => {
                self.app.folders.active = side;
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
            Intent::Answer { target, choice } => {
                let id = match target {
                    Target::Ghost(id) => Some(id),
                    Target::Row(row) => self.app.folders.tab(key).and_then(|tab| {
                        let relative = tab.folder.relative(row);
                        Some(self.landing.get(&key)?.rows.get(relative.as_ref())?.id)
                    }),
                };
                if let Some(id) = id
                    && self.app.edits.contains_key(&id)
                {
                    self.edit_answer(id, choice);
                } else if let Some(id) = id {
                    self.reply(key, id, choice);
                } else if let Target::Row(row) = target
                    && let Some(file) = self.node_of(key, row)
                    && let Some(id) =
                        self.app.edits.iter().find_map(|(&id, session)| {
                            (session.copy.original == file).then_some(id)
                        })
                {
                    self.edit_answer(id, choice);
                }
            }
            Intent::Ghost(NAMING) => (),
            Intent::Ghost(id) if self.app.edits.contains_key(&id) => self.ask(Dialog::Edits, ""),
            Intent::Ghost(id) => self.ask(Dialog::Transfer(id), ""),
            Intent::Drop {
                from,
                generation,
                onto,
            } => {
                let current = self
                    .app
                    .folders
                    .tab(from)
                    .is_some_and(|tab| tab.folder.generation == generation);
                let Some(source) = self.app.folders.side_of(from) else {
                    return;
                };
                let to = match onto {
                    Some(row) => self.node_of(key, row),
                    None => self.app.folders.tab(key).and_then(|tab| tab.node()),
                };
                if let Some(to) = to
                    && current
                    && !self.comparing()
                    && self.view.dialog.is_none()
                    && self.app.folders.is_front(from)
                {
                    let items = self.app.selection(source);
                    self.apply(Action::SendTo(items, to));
                }
            }
            Intent::DropPaths { paths, onto } => {
                let to = match onto {
                    Some(row) => self.node_of(key, row),
                    None => self.app.folders.tab(key).and_then(|tab| tab.node()),
                };
                if let Some(to) = to
                    && !self.comparing()
                    && self.view.dialog.is_none()
                {
                    self.apply(Action::Drop(paths, to));
                }
            }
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
