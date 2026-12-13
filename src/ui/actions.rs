//! Everything a view can ask the app to do. Views read the app and emit actions.
//! Nothing but `apply` changes app state on their behalf.
use super::{
    model::jobs,
    state::{Dialog, View},
    widgets::field::Focus,
};
use crate::{
    app::App,
    files::{Edit, Location},
    pane::{Column, Nav, Side},
};
use std::path::PathBuf;

pub enum Action {
    /// Make this pane the one the keyboard and the send control act on.
    Focus(Side),
    Navigate(Side, Location),
    History(Side, Nav),
    Refresh(Side),
    Open(Side, usize),
    Select {
        side: Side,
        row: usize,
        extend: bool,
        toggle: bool,
        /// Scroll the row into view, for keyboard movement.
        reveal: bool,
    },
    SelectAll(Side),
    Deselect(Side),
    Sort(Side, Column),
    Filter(Side, String),
    /// The list honoured a pending scroll request.
    Scrolled(Side, usize),
    Edit(Side, Edit),
    ToggleHidden,
    /// Send the selection in this pane to the other one.
    Send(Side),
    Drop(Vec<PathBuf>),
    Cancel(usize),
    CancelAll,
    /// Open the folder a finished transfer landed in.
    Visit(usize),
    ClearFinished,
    Connect(String),
    CancelConnect,
    Reconnect,
    Disconnect,
    /// Bring up the "Where to?" field, wherever it lives right now.
    ChooseHost,
    ReloadHosts,
    /// Read the tailnet device list. Only ever in response to the user asking.
    LoadDevices,
    /// Show a folder in the system file manager.
    Reveal(PathBuf),
    Notice(String),
    /// Abandon transfers and close the window.
    Quit,
}

/// What a view is given: the app to read, its own state to change, and somewhere to ask.
pub struct Cx<'a> {
    pub app: &'a App,
    pub view: &'a mut View,
    pub out: &'a mut Vec<Action>,
}

impl Cx<'_> {
    pub fn emit(&mut self, action: Action) {
        self.out.push(action);
    }
    pub fn connected(&self) -> bool {
        self.app.connection.is_some()
    }
}

impl App {
    pub(super) fn apply(&mut self, action: Action) {
        match action {
            Action::Focus(side) => self.active = side,
            Action::Navigate(side, to) => self.navigate(side, Nav::Go, to),
            Action::History(side, nav) => self.history(side, nav),
            Action::Refresh(side) => self.refresh(side),
            Action::Open(side, row) => self.open_row(side, row),
            Action::Select {
                side,
                row,
                extend,
                toggle,
                reveal,
            } => {
                self.active = side;
                let pane = self.pane_mut(side);
                pane.select(row, extend, toggle);
                if reveal {
                    pane.scroll_to = Some(row);
                }
            }
            Action::SelectAll(side) => {
                let pane = self.pane_mut(side);
                pane.selected = (0..pane.visible.len()).collect();
            }
            Action::Deselect(side) => self.pane_mut(side).clear_selection(),
            Action::Sort(side, column) => {
                let hidden = self.show_hidden;
                let pane = self.pane_mut(side);
                // A second click reverses. Sizes and dates start largest and newest first.
                pane.descending = if pane.column == column {
                    !pane.descending
                } else {
                    column != Column::Name
                };
                pane.column = column;
                pane.sort(hidden);
                pane.scroll_to = Some(0);
            }
            Action::Filter(side, text) => {
                let hidden = self.show_hidden;
                let pane = self.pane_mut(side);
                pane.search = text;
                pane.filter(hidden);
                pane.scroll_to = Some(0);
            }
            Action::Scrolled(side, row) => {
                let pane = self.pane_mut(side);
                if pane.scroll_to == Some(row) {
                    pane.scroll_to = None;
                }
            }
            Action::Edit(side, edit) => self.edit(side, edit),
            Action::ToggleHidden => self.toggle_hidden(),
            Action::Send(side) => self.enqueue(side),
            Action::Drop(paths) => self.drop_paths(paths),
            Action::Cancel(index) => {
                if index < self.jobs.len() {
                    self.cancel(index);
                }
            }
            Action::CancelAll => {
                for index in 0..self.jobs.len() {
                    if jobs::pending(&self.jobs[index]) {
                        self.cancel(index);
                    }
                }
            }
            Action::Visit(index) => self.visit(index),
            Action::ClearFinished => self.jobs.retain(jobs::pending),
            Action::Connect(target) => self.connect(target),
            Action::CancelConnect => {
                let previous = self.target.clone();
                if self.disconnect() {
                    self.view.address = previous;
                    self.view.connect.focus = Focus::TakeAndSelect;
                }
            }
            Action::Reconnect => self.connect(self.target.clone()),
            Action::Disconnect => {
                self.disconnect();
            }
            Action::ChooseHost => self.choose_host(),
            Action::ReloadHosts => self.reload_hosts(),
            Action::LoadDevices => {
                self.view.connect.tailnet = true;
                // Asking came from a click. Give the keyboard back to the field.
                self.view.connect.focus = Focus::Take;
                self.reload_devices();
            }
            Action::Reveal(path) => {
                if let Err(err) = open::that_detached(path) {
                    self.notice(err.to_string());
                }
            }
            Action::Notice(message) => self.notice(message),
            Action::Quit => {
                for index in 0..self.jobs.len() {
                    self.cancel(index);
                }
                self.view.quitting = true;
            }
        }
    }

    fn visit(&mut self, index: usize) {
        let Some(job) = self.jobs.get(index) else {
            return;
        };
        let (side, folder) = jobs::destination(job);
        if side == Side::Remote && !(self.connection.is_some() && self.target == job.host) {
            self.notice(format!("Connect to {} to open this folder.", job.host));
            return;
        }
        self.active = side;
        self.navigate(side, Nav::Go, folder);
    }

    fn choose_host(&mut self) {
        if self.connecting() {
            return;
        }
        self.reload_hosts();
        if self.view.connect.tailnet {
            self.reload_devices();
        }
        self.view.connect.cursor = None;
        self.view.connect.focus = Focus::TakeAndSelect;
        if self.connection.is_some() {
            self.view.address.clear();
            self.view.connection_error = None;
            self.view.ask(Dialog::Connect, String::new());
        }
    }
}
