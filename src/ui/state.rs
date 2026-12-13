//! What the interface remembers between frames. None of it is app data.
use super::{
    model::{places, preferences::Preferences},
    widgets::field::Focus,
};
use crate::{files::Kind, pane::Side};
use eframe::egui::{Context, Pos2};
use std::time::Instant;

/// A question the window is asking. One at a time.
#[derive(Clone)]
pub enum Dialog {
    /// Choose another host while one is connected.
    Connect,
    Transfer(u64),
    Pin,
    Compare,
    Preview(Side, usize, crate::transfer::Node),
    Settings,
    Editor,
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
    /// The user asked to see tailnet devices. Nothing is read from Tailscale before that.
    pub tailnet: bool,
    /// The highlighted row, once an arrow key has moved it.
    pub cursor: Option<usize>,
    /// Hand the field the keyboard on the next frame.
    pub focus: Focus,
}

/// Where things ended up this frame. Views later in the frame read it.
#[derive(Clone, Copy, Default)]
pub struct Frame {
    pub sidebar: bool,
    /// One pane at a time.
    pub compact: bool,
    /// Centre of the send control.
    pub seam: Pos2,
}

#[derive(Default)]
pub struct View {
    pub notice: Option<(String, Instant)>,
    pub connection_error: Option<String>,
    /// The sidebar shows the queue instead of places.
    pub transfers: bool,
    pub sync_download: bool,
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
    /// The pane a drag of files started in.
    pub(super) drag: Option<Side>,
    pub(super) drop_folder: Option<crate::transfer::Node>,
    /// The user's choice about the sidebar, where the window is wide enough to honour it.
    pub(super) sidebar: Option<bool>,
    /// Share of the width given to the local pane.
    pub(super) split: Option<f32>,
    pub(super) opened: [Option<Instant>; 2],
    pub quitting: bool,
    pub(super) frame: Frame,
}

impl View {
    pub fn preview(&mut self, side: Side, row: usize, file: crate::transfer::Node) {
        self.ask(Dialog::Preview(side, row, file), String::new());
    }
    pub fn new(ctx: &Context) -> Self {
        let preferences = Preferences::load();
        preferences.apply_motion(ctx);
        Self {
            preferences,
            places: places::standard(),
            connect: Connect {
                focus: Focus::TakeAndSelect,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// A folder finished loading somewhere new. Its rows fade in.
    pub fn folder_opened(&mut self, side: Side) {
        self.opened[side as usize] = Some(Instant::now());
    }

    /// Forget everything tied to one connection attempt.
    pub fn reset_connection(&mut self) {
        self.connect_started = None;
        if matches!(self.dialog, Some(Dialog::Connect)) {
            self.dialog = None;
        }
        self.connect.cursor = None;
        self.connect.focus = Focus::TakeAndSelect;
        self.connection_error = None;
        self.address.clear();
        if self.search == Some(Side::Remote) {
            self.search = None;
            self.search_text.clear();
        }
        self.drag = None;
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
