//! Everything a view can ask for. Views read the model and emit actions; nothing but
//! [`Desktop::apply`] changes the model on their behalf.
use super::{
    Desktop, JobAction,
    state::{Dialog, Focus, Menu, RailField},
};
use crate::model::PaneId;
use crate::model::{Answer, Batch, Place, Stage, Status, TabId};
use engine::{
    address::Request,
    book::Pair,
    compare::Scope,
    files::Edit,
    transfer::{Node, Policy},
};
use explorer::{
    Location,
    folder::{Column, Mode, Nav},
};
use gpui::{prelude::*, *};
use kit::Tap;
use std::path::PathBuf;

#[derive(Clone)]
pub(super) enum Action {
    /// Give this pane keyboard focus.
    Focus(PaneId),
    Navigate(PaneId, Location),
    /// Go somewhere and select a name there once it is listed.
    Reveal(PaneId, Location, String),
    History(PaneId, Nav),
    Refresh(PaneId),
    Open(PaneId, usize),
    SelectAll(PaneId),
    Deselect(PaneId),
    Sort(PaneId, Column),
    Descending(PaneId, bool),
    Filter(PaneId, String),
    Layout(PaneId, Mode),
    FoldersFirst(PaneId, bool),
    ToggleHidden(PaneId),
    /// Make one change in a folder.
    Edit(Node, Edit),
    /// Send the selection of this side across the seam.
    Send(PaneId),
    Drop {
        items: Vec<(Node, explorer::Kind)>,
        folder: Node,
        moving: bool,
    },
    Duplicate(PaneId),
    Copy(PaneId, bool),
    Cut(PaneId),
    Paste(PaneId),
    Job(u64, JobAction),
    Answer(Vec<u64>, Answer),
    Batch(Batch),
    ClearFinished,
    /// A new tab on this side, asking where to.
    NewTab(PaneId),
    /// A folder on this computer in a tab of its own.
    OpenHere(PaneId, PathBuf),
    /// A place, in the asking tab in front or a new one.
    OpenIn(PaneId, Request),
    /// The same folder again, in a tab behind.
    Again(TabId),
    Bring(TabId),
    Cross(TabId),
    SwapSides,
    /// Also send to this tab while it stands behind.
    Tick(TabId),
    CloseTab(TabId),
    CloseOthers(TabId),
    Connect(TabId, String),
    CancelConnect(TabId),
    Reconnect(String),
    Disconnect(String),
    OpenPair(Pair, bool),
    Pin(String),
    Forget(Pair),
    ToggleLink,
    Preview(PaneId, usize),
    EditFile(Node),
    StopEdit(u64),
    SetEditor(String),
    /// Set the two folders in front against each other.
    Compare,
    CloseCompare,
    /// Tick or clear rows of the comparison, as seen from one side.
    TickRows {
        rows: Vec<usize>,
        source: engine::Side,
        on: bool,
    },
    Review(engine::Side),
    Sync(Scope),
    ClearHistory,
    TogglePrivacy,
    ReloadHosts,
    /// Read the tailnet device list. Only ever in response to the user asking.
    LoadDevices,
    /// Stop looking at the tailnet, until asked again.
    ForgetDevices,
    #[cfg(windows)]
    Wsl(Option<String>),
    /// Show a folder in the system file manager.
    ShowInSystem(PathBuf),
    /// Stop pending work and close the window after writers have settled.
    Quit {
        restart: bool,
    },
}

impl Action {
    pub(super) fn open_folder(side: PaneId, folder: Node) -> Self {
        match folder {
            Node::Local(path) => Self::OpenHere(side, path),
            Node::Remote(host, path) => Self::OpenIn(side, Request::new(host, Some(path))),
        }
    }
}

/// Make an element answer a click with an action.
pub(super) trait Act: Tap + Sized {
    fn action(
        self,
        id: impl Into<ElementId>,
        cx: &Context<Desktop>,
        action: Action,
    ) -> Stateful<Div> {
        self.tap(id, cx, move |this: &mut Desktop| this.apply(action.clone()))
    }

    fn sheet_action(
        self,
        id: impl Into<ElementId>,
        cx: &Context<Desktop>,
        action: Action,
    ) -> Stateful<Div> {
        self.tap(id, cx, move |this: &mut Desktop| {
            this.dismiss();
            this.apply(action.clone());
        })
    }
}

impl Act for Div {}

impl Desktop {
    pub(super) fn apply(&mut self, action: Action) {
        // Choosing a destination from the shelf, Sites or the transfer
        // queue returns to the workspace before navigating.
        if self.settings.is_some()
            && matches!(
                action,
                Action::Navigate(..)
                    | Action::Bring(_)
                    | Action::OpenHere(..)
                    | Action::OpenIn(..)
                    | Action::OpenPair(..)
                    | Action::Job(_, JobAction::Visit)
                    | Action::NewTab(_)
                    | Action::Cross(_)
                    | Action::SwapSides
                    | Action::Again(_)
            )
        {
            self.leave_settings();
            self.close_fields();
        }
        if let Action::Navigate(side, _) | Action::History(side, _) | Action::Reveal(side, ..) =
            &action
        {
            self.close_search(*side);
        }
        self.perform(action);
        // A change of layout or of selection can call for folders beside the one in front.
        self.app.read_branches();
    }

    fn perform(&mut self, action: Action) {
        let app = &mut self.app;
        match action {
            Action::Focus(side) => app.folders.focus(side),
            Action::Navigate(side, to) => {
                app.folders.focus(side);
                app.navigate(side, Nav::Go, to)
            }
            Action::Reveal(side, to, name) => {
                let pane = app.pane_mut(side);
                if pane.path == to {
                    if let Some(row) = pane.find(&name) {
                        pane.select(row, false, false);
                        pane.scroll_to = Some(row);
                    }
                } else {
                    pane.reveal = Some((pane.generation + 1, name));
                    app.navigate(side, Nav::Go, to);
                }
            }
            Action::History(side, nav) => {
                app.folders.focus(side);
                app.history(side, nav)
            }
            Action::Refresh(side) => {
                self.apps.refresh();
                app.refresh(side);
                if self.searching(self.app.folders.front(side).id)
                    && let Some(search) = self.app.search.take()
                {
                    self.refine_search(side, search.query);
                }
            }
            Action::SelectAll(side) => app.pane_mut(side).select_all(),
            Action::Deselect(side) => app.pane_mut(side).clear_selection(),
            Action::Sort(side, column) => app.pane_mut(side).sort_by(column),
            Action::Descending(side, on) => app.pane_mut(side).set_descending(on),
            Action::Filter(side, text) => {
                let pane = app.pane_mut(side);
                pane.search = text;
                pane.filter();
                pane.scroll_to = Some(0);
            }
            Action::Layout(side, mode) => {
                app.folders.focus(side);
                app.pane_mut(side).set_mode(mode)
            }
            Action::FoldersFirst(side, on) => app.pane_mut(side).set_folders_first(on),
            Action::ToggleHidden(side) => {
                app.pane_mut(side).toggle_hidden();
                if app.comparison.is_open() {
                    app.compare();
                }
            }
            Action::Edit(folder, edit) => app.edit(folder, edit),
            Action::Send(side) => {
                if app.folders.pane_count() > 2 {
                    let source = app.folders.front(side).id;
                    self.open_menu(Menu::Destination(source), self.pane_anchor(side));
                    return;
                }
                let peer = app.folders.ensure_other(side);
                if app.listing(peer) {
                    app.send(side);
                } else {
                    // Nowhere to send to yet: the other side is asked where.
                    app.folders.focus(peer);
                    self.view.focus_address = Focus::TakeAndSelect;
                }
            }
            Action::Drop {
                items,
                folder,
                moving,
            } => app.drop_into(items, folder, moving),
            Action::Duplicate(side) => app.duplicate(side),
            Action::Copy(side, desktop) => app.copy(side, desktop),
            Action::Cut(side) => app.cut(side),
            Action::Paste(side) => app.paste(side),
            Action::Job(id, action) => {
                let Some((i, job)) = app.jobs.find(id) else {
                    return;
                };
                if !action.available(job) {
                    return;
                }
                match action {
                    JobAction::Pause => app.pause(i),
                    JobAction::Retry => app.retry(i, false),
                    JobAction::Restart => app.retry(i, true),
                    JobAction::Cancel => app.cancel(i),
                    JobAction::Merge => app.resolve(i, Policy::SkipExisting, None),
                    JobAction::Replace => app.resolve(i, Policy::Replace, None),
                    JobAction::KeepBoth(name) => app.resolve(i, Policy::Ask, Some(name)),
                    JobAction::Visit => {
                        let folder = job.task.to.parent();
                        let name = job.task.to.name().to_owned();
                        self.go_to_folder(folder, Some(name));
                    }
                }
            }
            Action::Answer(ids, choice) => app.answer_conflicts(ids, choice),
            Action::Batch(action) => app.batch(action),
            Action::ClearFinished => {
                app.jobs
                    .retain(|j| !matches!(j.status, Status::Done | Status::Canceled));
                app.save_jobs();
            }
            Action::NewTab(side) => {
                self.close_fields();
                self.app.close_comparison();
                self.app.folders.open(side, Place::Asking);
                self.refresh_picker();
            }
            Action::OpenHere(side, path) => {
                app.close_comparison();
                app.open_here(side, path)
            }
            Action::OpenIn(side, request) => {
                app.close_comparison();
                app.open_in(side, request)
            }
            Action::Again(id) => {
                let Some(tab) = app.folders.tab(id) else {
                    return;
                };
                let Some(side) = app.folders.side_of(id) else {
                    return;
                };
                match tab.node() {
                    Some(Node::Local(path)) => app.open_here(side, path),
                    Some(Node::Remote(host, path)) => {
                        let fresh = app.folders.open(side, Place::Asking);
                        app.open_request(Request::new(host, Some(path)), Some(fresh));
                    }
                    None => (),
                }
                // The new one stands behind: the folder being looked at stays in front.
                app.folders.bring(id);
            }
            Action::Bring(id) => {
                if !app.folders.is_front(id)
                    || app
                        .folders
                        .side_of(id)
                        .is_some_and(|p| !app.folders.pair().contains(&p))
                {
                    app.close_comparison();
                    self.close_fields();
                }
                self.app.folders.bring(id);
                if self.app.stage(id) == Stage::Asking {
                    self.view.focus_address = Focus::TakeAndSelect;
                }
            }
            Action::Cross(id) => {
                app.close_comparison();
                self.close_fields();
                self.app.folders.cross(id)
            }
            Action::SwapSides => {
                app.close_comparison();
                self.close_fields();
                self.app.folders.swap()
            }
            Action::Tick(id) => {
                if let Some(tab) = app.folders.tab_mut(id) {
                    tab.ticked = !tab.ticked;
                }
            }
            Action::CloseTab(id) => self.request_close(vec![id]),
            Action::CloseOthers(id) => {
                let Some(side) = app.folders.side_of(id) else {
                    return;
                };
                let others: Vec<TabId> = app
                    .folders
                    .stack(side)
                    .map(|tab| tab.id)
                    .filter(|&other| other != id)
                    .collect();
                self.request_close(others);
            }
            Action::Connect(tab, target) => app.connect(tab, target),
            Action::CancelConnect(tab) => {
                app.cancel_open(tab);
                self.view.focus_address = Focus::TakeAndSelect;
            }
            Action::Reconnect(host) => app.reconnect(&host),
            Action::Disconnect(host) => {
                if app.crossing(&host) > 0 {
                    let tabs = app.folders.on_host(&host).map(|tab| tab.id).collect();
                    self.request_close(tabs);
                } else {
                    app.disconnect(&host);
                }
            }
            Action::OpenPair(pair, link) => {
                app.close_comparison();
                // A pair opens with its host on the right and its folder here on the left.
                let pane = app.folders.active;
                app.folders.ensure_other(pane);
                app.open_in(app.folders.pair()[1], pair.route(link));
            }
            Action::Pin(name) => app.pin(name),
            Action::Forget(pair) => app.forget(pair),
            Action::Open(side, row) | Action::Preview(side, row) => {
                let file = if matches!(action, Action::Open(..)) {
                    app.open_row(side, row)
                } else {
                    app.preview(side, row)
                };
                if let Some(file) = file {
                    self.view.ask(Dialog::Preview(side, file), String::new());
                }
            }
            Action::EditFile(node) => app.edit_file(node),
            Action::StopEdit(id) => app.stop_edit(id),
            Action::SetEditor(value) => {
                app.book.editor = (!value.trim().is_empty()).then(|| value.trim().to_owned());
                app.save_book();
            }
            Action::ToggleLink => app.toggle_link(),
            Action::Compare => {
                if app.folders.multiple() && app.folders.pair().into_iter().all(|p| app.listing(p))
                {
                    self.close_fields();
                    self.app.compare()
                } else {
                    app.notice("Comparing needs a folder on each side.")
                }
            }
            Action::Review(source) => {
                if app
                    .comparison
                    .ready()
                    .is_some_and(|(_, table)| table.totals(source).count > 0)
                {
                    self.view.ask(
                        Dialog::Review {
                            source,
                            both: false,
                        },
                        String::new(),
                    );
                } else {
                    app.notice("Tick at least one item on this side.");
                }
            }
            Action::CloseCompare => app.close_comparison(),
            Action::Sync(scope) => app.synchronize(scope),
            Action::TickRows { rows, source, on } => app.tick(&rows, source, on),
            Action::ClearHistory => app.clear_history(),
            Action::TogglePrivacy => {
                app.book.private = !app.book.private;
                if app.book.private {
                    app.clear_history();
                } else {
                    app.save_book();
                }
            }
            Action::ReloadHosts => app.reload_hosts(),
            #[cfg(windows)]
            Action::Wsl(name) => app.list_wsl(name),
            Action::ForgetDevices => {
                self.view.tailnet = false;
                app.preferences.tailnet = false;
                app.preferences.save();
                app.devices = engine::tailscale::Devices::Idle;
            }
            Action::LoadDevices => {
                self.view.tailnet = true;
                if !app.preferences.tailnet {
                    app.preferences.tailnet = true;
                    app.preferences.save();
                }
                // Asking came from a click. Give the keyboard back to the field.
                self.view.focus_address = Focus::Take;
                app.reload_devices();
            }
            Action::ShowInSystem(path) => app.open_local(path),
            Action::Quit { restart } => {
                app.updates.restart = restart;
                app.quitting = true;
                app.batch(Batch::Close);
            }
        }
    }

    fn request_close(&mut self, tabs: Vec<TabId>) {
        let closing = self.app.closing(tabs);
        if closing.hosts.is_empty() {
            self.close_tabs(closing);
        } else {
            self.ask(Dialog::Leave(closing), "");
        }
    }

    pub(super) fn close_tabs(&mut self, closing: crate::model::Closing) {
        for &id in &closing.tabs {
            let owns_rail = self.view.rail.is_some_and(|(side, _)| {
                self.app.folders.side_of(id) == Some(side) && self.app.folders.is_front(id)
            });
            if owns_rail || self.view.naming.as_ref().is_some_and(|n| n.tab == id) {
                self.close_fields();
            }
            self.states.remove(&id);
        }
        self.app.close_tabs(closing);
        if self.app.folders.empty() {
            self.view.focus_address = Focus::Take;
        }
    }

    /// A tab's filter, path field or row being named belongs to the folder it was opened
    /// on. When another folder comes forward they close.
    pub(super) fn close_fields(&mut self) {
        if let Some((side, RailField::Filter)) = self.view.rail.take()
            && self.app.folders.panes().contains(&side)
        {
            self.clear_filter(side);
        }
        self.view.naming = None;
    }

    /// The shelf prefers the active tab on the same device. A transfer uses the first
    /// compatible pane in layout order and reveals its file when possible.
    pub(super) fn go_to_folder(&mut self, folder: Node, reveal: Option<String>) {
        self.close_fields();
        let folders = &self.app.folders;
        // A sidebar click answers the new tab's question, even if another
        // tab already shows that folder.
        if reveal.is_none() && self.app.stage(folders.front(folders.active).id) == Stage::Asking {
            return self.apply(Action::open_folder(folders.active, folder));
        }
        if let Some(id) = folders.showing(&folder).map(|tab| tab.id) {
            self.apply(Action::Bring(id));
            self.close_search(self.shown());
            if let Some(name) = reveal {
                self.apply(Action::Reveal(
                    self.app.folders.active,
                    folder.location(),
                    name,
                ));
            }
            return;
        }
        if reveal.is_none()
            && let Some(host) = folder.host()
        {
            if let Some(id) = folders.host_tab(host) {
                self.apply(Action::Bring(id));
                return self.apply(Action::Navigate(self.app.folders.active, folder.location()));
            }
            return self.apply(Action::open_folder(folders.connection_pane(), folder));
        }
        let side = if reveal.is_none() {
            folders
                .preferred()
                .find(|&side| folders.front(side).is_here())
        } else {
            folders.fronts().find_map(|(side, tab)| match folder {
                Node::Local(_) if tab.is_here() => Some(side),
                Node::Remote(..) if tab.host().is_some() => Some(side),
                _ => None,
            })
        };
        match (side, folder) {
            (Some(side), Node::Local(path)) => {
                let at = Location::Local(path);
                self.app.folders.focus(side);
                self.apply(match reveal {
                    Some(name) => Action::Reveal(side, at, name),
                    None => Action::Navigate(side, at),
                });
            }
            (_, folder) => self.apply(Action::open_folder(side.unwrap_or(folders.active), folder)),
        }
    }
}
