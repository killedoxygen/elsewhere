//! What the interface remembers between frames. None of it is app data.
use super::model::{places, preferences::Preferences};
use crate::{files::Kind, pane::Side};
#[derive(Default, Clone, Copy, PartialEq)]
pub enum Focus {
    #[default]
    Leave,
    Take,
    TakeAndSelect,
}
use std::time::Instant;

/// A question the window is asking. One at a time.
#[derive(Clone)]
pub enum Dialog {
    /// Choose another host while one is connected.
    Connect,
    Server(super::views::connect::form::ServerForm),
    Transfer(u64),
    Pin,
    Preview(Side, usize, crate::transfer::Node),
    Versions(std::sync::Arc<[crate::files::Entry; 2]>, Side),
    Settings,
    Review {
        source: Side,
        both: bool,
    },
    Editor,
    Bandwidth,
    Find(Side),
    Results(Side),
    Permissions(std::sync::Arc<crate::app::Selection>),
    Prefix(std::sync::Arc<crate::app::Selection>),
    Sites,
    SiteAddress(Option<u64>),
    SiteName(Option<u64>, String),
    ForgetSite(u64),
    ImportSites(crate::workspace::sites::Import),
    Edits,
    GoTo(Side),
    Rename(Side, String),
    NewFolder(Side),
    Delete(Side, String, Kind),
    /// Closing would abandon transfers.
    Quit,
}

/// The "Where to?" field and the list under it.
#[derive(Default)]
pub struct Connect {
    /// The local folder can own the keyboard even before a server is open.
    pub local: bool,
    /// The user asked to see tailnet devices. Nothing is read from Tailscale before that.
    pub tailnet: bool,
    /// The highlighted row, once an arrow key has moved it.
    pub cursor: Option<usize>,
    /// The line OpenSSH gave is shown under the sentence about it.
    pub details: bool,
    /// Hand the field the keyboard on the next frame.
    pub focus: Focus,
}

#[derive(Default)]
pub struct View {
    pub notice: Option<(String, Instant)>,
    pub connection_error: Option<String>,
    /// The sidebar shows the queue instead of places.
    pub transfers: bool,
    /// Briefly mark completed files when their folder refreshes.
    pub(super) arrivals: [std::collections::VecDeque<(String, Instant)>; 2],
    pub conflict_set: [Vec<u64>; 2],
    pub table: super::model::sides::Table,
    /// Text in the "Where to?" field.
    pub address: String,
    pub connect_started: Option<Instant>,
    pub preferences: Preferences,
    pub(super) places: Vec<places::Place>,
    pub(super) connect: Connect,
    pub(super) dialog: Option<Dialog>,
    /// Text in the open dialog's field.
    pub(super) prompt: String,
    pub(super) focus_prompt: Focus,
    /// The pane whose toolbar has turned into a filter field.
    pub(super) search: Option<Side>,
    pub(super) search_text: String,
    pub(super) focus_search: Focus,
    /// The user's choice about the sidebar, where the window is wide enough to honour it.
    pub(super) sidebar: Option<bool>,
    /// Share of the width given to the local pane.
    pub(super) split: Option<f32>,
    pub(super) opened: [Option<Instant>; 2],
    pub quitting: bool,
    pub(super) sidebar_visible: bool,
}

impl View {
    pub fn arrived(&mut self, side: Side, name: &str) {
        if self.preferences.reduce_motion {
            return;
        }
        let arrivals = &mut self.arrivals[side as usize];
        if arrivals.len() == 32 {
            arrivals.pop_front();
        }
        arrivals.push_back((name.to_owned(), Instant::now()));
    }
    pub fn has_sidebar(&self) -> bool {
        self.sidebar_visible
    }
    pub fn preview(&mut self, side: Side, row: usize, file: crate::transfer::Node) {
        self.ask(Dialog::Preview(side, row, file), String::new());
    }
    pub fn versions(&mut self, files: [crate::files::Entry; 2], active: Side) {
        self.ask(
            Dialog::Versions(std::sync::Arc::new(files), active),
            String::new(),
        );
    }

    pub fn new() -> Self {
        let preferences = Preferences::load();
        Self {
            places: places::standard(),
            connect: Connect {
                focus: Focus::TakeAndSelect,
                tailnet: preferences.tailnet,
                ..Default::default()
            },
            preferences,
            ..Default::default()
        }
    }

    /// A folder finished loading somewhere new. Its rows fade in.
    pub fn folder_opened(&mut self, side: Side) {
        self.arrivals[side as usize].clear();
        self.conflict_set[side as usize].clear();
        self.opened[side as usize] = Some(Instant::now());
    }

    /// Forget everything tied to one connection attempt.
    pub fn reset_connection(&mut self) {
        self.conflict_set = Default::default();
        self.connect_started = None;
        if matches!(self.dialog, Some(Dialog::Connect)) {
            self.dialog = None;
        }
        self.connect.local = false;
        self.connect.cursor = None;
        self.connect.details = false;
        self.connect.focus = Focus::TakeAndSelect;
        self.connection_error = None;
        self.address.clear();
        if self.search == Some(Side::Remote) {
            self.search = None;
            self.search_text.clear();
        }
    }

    pub(super) fn ask(&mut self, dialog: Dialog, prompt: String) {
        self.dialog = Some(dialog);
        self.prompt = prompt;
        self.focus_prompt = Focus::TakeAndSelect;
    }

    pub(super) fn open_search(&mut self, side: Side) {
        self.search = Some(side);
        self.search_text.clear();
        self.focus_search = Focus::TakeAndSelect;
    }
}
