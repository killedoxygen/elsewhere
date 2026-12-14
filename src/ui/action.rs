//! Everything a view can ask for. Views read the model and emit actions; nothing but
//! [`Desktop::apply`] changes the model on their behalf.
use super::{
    Desktop,
    state::{Dialog, Focus},
};
use crate::model::{Answer, Batch, Place, Stage, Status, TabId};
use engine::{
    Side,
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
pub enum Action {
    /// Make this pane the source for keyboard commands and transfers.
    Focus(Side),
    Navigate(Side, Location),
    /// Go somewhere and select a name there once it is listed.
    Reveal(Side, Location, String),
    History(Side, Nav),
    Refresh(Side),
    Open(Side, usize),
    SelectAll(Side),
    Deselect(Side),
    Sort(Side, Column),
    Descending(Side, bool),
    Filter(Side, String),
    Layout(Side, Mode),
    FoldersFirst(Side, bool),
    ToggleHidden(Side),
    /// Make one change in a folder.
    Edit(Node, Edit),
    /// Send the selection of this side across the seam.
    Send(Side),
    /// Copy these into a folder under their own names.
    SendTo(Vec<(Node, explorer::Kind)>, Node),
    Drop(Vec<PathBuf>, Node),
    Duplicate(Side),
    Copy(Side, bool),
    Paste(Side),
    Cancel(usize),
    Pause(usize),
    Retry(usize, bool),
    Answer(Vec<u64>, Answer),
    Resolve(usize, Policy, Option<String>),
    Batch(Batch),
    /// Open the folder a finished transfer landed in.
    Visit(usize),
    ClearFinished,
    /// A new tab on this side, asking where to.
    NewTab(Side),
    /// A folder on this computer in a tab of its own.
    OpenHere(Side, PathBuf),
    /// A place, in the asking tab in front or a new one.
    OpenIn(Side, Request),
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
    Preview(Side, usize),
    EditFile(Node),
    StopEdit(u64),
    SetEditor(String),
    /// Set the two folders in front against each other.
    Compare,
    CloseCompare,
    /// Tick or clear rows of the comparison, as seen from one side.
    TickRows {
        rows: Vec<usize>,
        source: Side,
        on: bool,
    },
    Review(Side),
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
    Quit,
}

/// Make an element answer a click with an action.
pub trait Act {
    fn action(
        self,
        id: impl Into<ElementId>,
        cx: &Context<Desktop>,
        action: Action,
    ) -> Stateful<Div>;
}

impl Act for Div {
    fn action(
        self,
        id: impl Into<ElementId>,
        cx: &Context<Desktop>,
        action: Action,
    ) -> Stateful<Div> {
        self.tap(id, cx, move |this: &mut Desktop| this.apply(action.clone()))
    }
}

impl Desktop {
    pub(super) fn apply(&mut self, action: Action) {
        self.perform(action);
        // A change of layout or of selection can call for folders beside the one in front.
        self.app.read_branches();
    }

    fn perform(&mut self, action: Action) {
        let app = &mut self.app;
        match action {
            Action::Focus(side) => app.folders.active = side,
            Action::Navigate(side, to) => app.navigate(side, Nav::Go, to),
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
            Action::History(side, nav) => app.history(side, nav),
            Action::Refresh(side) => app.refresh(side),
            Action::Open(side, row) => app.open_row(side, row),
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
            Action::Layout(side, mode) => app.pane_mut(side).set_mode(mode),
            Action::FoldersFirst(side, on) => app.pane_mut(side).set_folders_first(on),
            Action::ToggleHidden(side) => {
                app.pane_mut(side).toggle_hidden();
                if app.comparison.is_open() {
                    app.compare();
                }
            }
            Action::Edit(folder, edit) => app.edit(folder, edit),
            Action::Send(side) => {
                if app.listing(side.opposite()) {
                    let before = app.jobs.len();
                    app.send(side);
                    if app.jobs.len() > before {
                        self.motion.sent(side);
                    }
                } else {
                    // Nowhere to send to yet: the other side is asked where.
                    app.folders.active = side.opposite();
                    self.view.focus_address = Focus::TakeAndSelect;
                }
            }
            Action::SendTo(items, folder) => app.send_to(items, &[folder]),
            Action::Drop(paths, folder) => app.drop_paths(paths, folder),
            Action::Duplicate(side) => app.duplicate(side),
            Action::Copy(side, desktop) => {
                self.view.cut.clear();
                app.copy(side, desktop)
            }
            Action::Paste(side) => {
                self.view.cut.clear();
                app.paste(side)
            }
            Action::Pause(i) => app.pause(i),
            Action::Retry(i, restart) => app.retry(i, restart),
            Action::Answer(ids, choice) => app.answer_conflicts(ids, choice),
            Action::Resolve(i, policy, name) => app.resolve(i, policy, name),
            Action::Cancel(index) => {
                if index < app.jobs.len() {
                    app.cancel(index);
                }
            }
            Action::Batch(action) => app.batch(action),
            Action::Visit(index) => self.visit(index),
            Action::ClearFinished => {
                app.jobs
                    .retain(|j| !matches!(j.status, Status::Done | Status::Canceled));
                app.save_jobs();
            }
            Action::NewTab(side) => {
                app.close_comparison();
                app.folders.open(side, Place::Asking);
                app.reload_hosts();
                if self.view.tailnet {
                    app.reload_devices();
                }
                self.view.focus_address = Focus::TakeAndSelect;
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
                match (&tab.place, &tab.folder.path) {
                    (Place::Here, Location::Local(path)) => {
                        let path = path.clone();
                        app.open_here(side, path)
                    }
                    (Place::Host(host), Location::Remote(path)) => {
                        let request = Request {
                            host: host.clone(),
                            path: Some(path.clone()),
                            ..Default::default()
                        };
                        let fresh = app.folders.open(side, Place::Asking);
                        app.open_request(request, Some(fresh));
                    }
                    _ => (),
                }
                // The new one stands behind: the folder being looked at stays in front.
                app.folders.bring(id);
            }
            Action::Bring(id) => {
                if !app.folders.is_front(id) {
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
            Action::CloseTab(id) => self.close_tab(id),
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
                for other in others {
                    self.close_tab(other);
                }
            }
            Action::Connect(tab, target) => app.connect(tab, target),
            Action::CancelConnect(tab) => {
                app.cancel_open(tab);
                self.view.focus_address = Focus::TakeAndSelect;
            }
            Action::Reconnect(host) => app.reconnect(&host),
            Action::Disconnect(host) => {
                if app.crossing(&host) > 0 {
                    self.ask(Dialog::Leave(host), "");
                } else {
                    app.disconnect(&host);
                }
            }
            Action::OpenPair(pair, link) => {
                app.close_comparison();
                // A pair opens with its host on the right and its folder here on the left.
                app.open_in(Side::Right, pair.route(link));
            }
            Action::Pin(name) => app.pin(name),
            Action::Forget(pair) => app.forget(pair),
            Action::Preview(side, row) => {
                if let Some(file) = app.preview(side, row) {
                    self.view
                        .ask(Dialog::Preview(side, row, file), String::new());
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
                if app.listing(Side::Left) && app.listing(Side::Right) {
                    self.close_fields();
                    self.app.compare()
                } else {
                    app.notice("Comparing needs a folder on each side.")
                }
            }
            Action::Review(source) => {
                if app
                    .comparison
                    .table()
                    .is_some_and(|table| table.totals(source).count > 0)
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
            Action::ShowInSystem(path) => {
                if let Err(err) = open::that_detached(path) {
                    app.notice(err.to_string());
                }
            }
            Action::Quit => {
                app.quitting = true;
                app.batch(Batch::Close);
            }
        }
    }

    /// Close a tab, asking first when that would stop files that are crossing.
    fn close_tab(&mut self, id: TabId) {
        let Some(tab) = self.app.folders.tab(id) else {
            return;
        };
        if let Some(host) = tab.host()
            && self.app.folders.on_host(host).count() == 1
            && self.app.crossing(host) > 0
        {
            let host = host.to_owned();
            return self.ask(Dialog::Leave(host), "");
        }
        self.close_fields();
        self.states.remove(&id);
        self.app.close_tab(id);
    }

    /// A tab's filter, path field or row being named belongs to the folder it was opened
    /// on. When another folder comes forward they close.
    pub(super) fn close_fields(&mut self) {
        for side in [Side::Left, Side::Right] {
            if self.view.filter == Some(side) {
                self.clear_filter(side);
            }
        }
        self.view.path = None;
        self.view.naming = None;
    }

    /// Open the folder a transfer landed in, in a tab that shows it or a new one.
    fn visit(&mut self, index: usize) {
        let Some(job) = self.app.jobs.get(index) else {
            return;
        };
        let folder = job.task.to.parent();
        let name = job.task.to.name().to_owned();
        let showing = self
            .app
            .folders
            .iter()
            .find(|tab| tab.node().as_ref() == Some(&folder))
            .map(|tab| tab.id);
        if let Some(id) = showing {
            self.apply(Action::Bring(id));
            if let Some(side) = self.app.folders.side_of(id) {
                self.apply(Action::Reveal(side, folder.location(), name));
            }
            return;
        }
        match folder {
            Node::Local(path) => {
                let side = [Side::Left, Side::Right]
                    .into_iter()
                    .find(|&side| self.app.folders.front(side).is_here())
                    .unwrap_or(Side::Left);
                self.app.folders.active = side;
                self.apply(Action::Reveal(side, Location::Local(path), name));
            }
            Node::Remote(host, path) => {
                let side = [Side::Right, Side::Left]
                    .into_iter()
                    .find(|&side| self.app.folders.front(side).host().is_some())
                    .unwrap_or(Side::Right);
                self.apply(Action::OpenIn(
                    side,
                    Request {
                        host,
                        path: Some(path),
                        ..Default::default()
                    },
                ));
            }
        }
    }
}
