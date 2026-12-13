//! Everything a view can ask the app to do. Views read the app and emit actions.
//! Nothing but `apply` changes app state on their behalf.
use super::state::View;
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
    Drop(Vec<PathBuf>, Option<crate::transfer::Node>),
    Copy(Side, bool),
    Paste(Side),
    SendTo(Side, crate::transfer::Node),
    Cancel(usize),
    Pause(usize),
    Retry(usize, bool),
    Resolve(usize, crate::transfer::Policy, Option<String>),
    OpenPair(crate::workspace::Pair, bool),
    Pin(String),
    Forget(crate::workspace::Pair),
    ToggleLink,
    Preview(Side, usize),
    ClosePreview,
    EditFile(crate::transfer::Node),
    StopEdit(u64),
    SetEditor(String),
    Compare(Side),
    CloseCompare,
    CheckChange(Option<usize>, bool),
    Sync(bool),
    ClearHistory,
    TogglePrivacy,
    Batch(crate::app::Batch),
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
    #[cfg(windows)]
    Wsl(Option<String>),
    /// Show a folder in the system file manager.
    Reveal(PathBuf),
    Notice(String),
    /// Stop pending work and close the window after writers have settled.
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
