//! Everything a view can ask the app to do. Views read the app and emit actions.
//! Nothing but `apply` changes app state on their behalf.
use crate::{
    files::{Edit, Location},
    pane::{Column, Nav, Side},
};
use std::path::PathBuf;

#[derive(Clone)]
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
    Edit(Side, Edit),
    ToggleHidden(Side),
    /// Send the selection in this pane to the other one.
    Send(Side),
    Drop(Vec<PathBuf>, Option<crate::transfer::Node>),
    Copy(Side, bool),
    Paste(Side),
    SendTo(Side, crate::transfer::Node),
    Cancel(usize),
    Pause(usize),
    Retry(usize, bool),
    Answer(Vec<u64>, crate::app::Answer),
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
    /// Line the two open folders up against each other.
    Compare,
    CloseCompare,
    /// Tick or clear rows of the comparison, as seen from one side.
    Tick {
        rows: Vec<usize>,
        source: Side,
        on: bool,
    },
    Review(Side),
    Sync(crate::workspace::compare::Scope),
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
    /// Stop looking at the tailnet, until asked again.
    ForgetDevices,
    #[cfg(windows)]
    Wsl(Option<String>),
    /// Show a folder in the system file manager.
    Reveal(PathBuf),
    Notice(String),
    /// Stop pending work and close the window after writers have settled.
    Quit,
}
