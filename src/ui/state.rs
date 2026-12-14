//! What the window remembers between frames. None of it is the model's.
use super::words::places;
use crate::model::{Selection, TabId};
use engine::{Side, transfer::Node};
use std::sync::Arc;

/// Whether a text field should take the keyboard on the next frame.
#[derive(Default, Clone, Copy, PartialEq)]
pub enum Focus {
    #[default]
    Leave,
    Take,
    TakeAndSelect,
}

/// A question the window is asking over everything else. One at a time.
#[derive(Clone)]
pub enum Dialog {
    Server(super::connect::form::ServerForm),
    Transfer(u64),
    /// Name the two folders in front as a pair.
    Pin,
    Preview(Side, usize, Node),
    /// The same name on both sides, and which of the two is being looked at.
    Versions(String, Side),
    Info(Arc<Selection>),
    Settings,
    Keys,
    Review {
        source: Side,
        both: bool,
    },
    Editor,
    Bandwidth,
    FileLimit,
    Find(Side),
    /// Change part of several names at once.
    Rename(Arc<Selection>),
    Sites,
    SiteAddress(Option<u64>),
    SiteName(Option<u64>, String),
    ForgetSite(u64),
    ImportSites(engine::book::sites::Import),
    Edits,
    Delete(Arc<Selection>),
    /// A host still has files crossing, and its last tab is being closed.
    Leave(String),
    /// Closing the window would stop what is crossing.
    Quit,
}

/// What a name being typed is the name of.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Named {
    /// Something that exists and is getting a new name.
    Existing,
    Folder,
    File,
}

/// A name being typed where the name is shown: on the item itself.
#[derive(Clone, PartialEq, Eq)]
pub struct Naming {
    pub tab: TabId,
    pub what: Named,
    /// The folder the item is in, as a path under the tab's folder. Empty for the
    /// folder itself; in a tree it can be one opened below it.
    pub within: String,
    /// The name it has now, when it exists.
    pub was: String,
}

impl Naming {
    /// The item's path under the tab's folder, as it is now.
    pub fn path(&self) -> String {
        if self.within.is_empty() {
            self.was.clone()
        } else {
            format!("{}/{}", self.within, self.was)
        }
    }
}

/// The one text field that has the keyboard.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// The "Where to?" field of a tab that is asking.
    Address(TabId),
    Filter(Side),
    /// The tab of one side turned into a path to type.
    Path(Side),
    /// A name being typed in a row.
    Name(TabId),
    /// The field of the open sheet.
    Prompt,
    /// The second field of a sheet that has two.
    Second,
}

/// A menu that is open, and what it is about.
#[derive(Clone, Copy)]
pub enum Menu {
    Workspace(Side),
    Review(u64),
    SavedEdit(u64),
    Ancestors(Side),
    /// What to do with everything that is crossing.
    Transfers,
    Protocols,
    /// One tab: its place, and what can be done with the tab.
    Tab(TabId),
    /// The tabs that did not fit on one side's rail.
    Tabs(Side),
    /// The folder in front on one side: new things, layout, what is shown.
    Folder(Side),
    /// The selection of one side, from the row that was clicked.
    File(Side, usize),
    /// Both folders: compare, save as a pair, swap, browse together.
    Pair,
    RemovePair(usize),
    /// The folders beside one part of a path.
    Beside(Side, usize),
    /// Where the folder on one side has been.
    Past(Side),
    /// The ways to order the folder on one side.
    Order(Side),
}

#[derive(Default)]
pub struct View {
    /// The list of everything crossing is open.
    pub transfers: bool,
    pub dialog: Option<Dialog>,
    /// Text in the open sheet's field, and in its second field.
    pub prompt: String,
    pub second: String,
    /// Which of a sheet's two fields is being typed into.
    pub on_second: bool,
    pub focus_prompt: Focus,
    /// The side whose tab has turned into a filter field.
    pub filter: Option<Side>,
    pub filter_text: String,
    /// The side whose tab has turned into a path to type.
    pub path: Option<Side>,
    pub path_text: String,
    /// A row whose name is being typed, in the folder in front of this tab.
    pub naming: Option<Naming>,
    pub name_text: String,
    /// Hand the field in a tab or a row the keyboard on the next frame.
    pub focus_field: Focus,
    /// Hand the "Where to?" field the keyboard on the next frame.
    pub focus_address: Focus,
    /// The user asked to see tailnet devices. Nothing is read from Tailscale before that.
    pub tailnet: bool,
    /// Share of the width given to the left folder.
    pub split: Option<f32>,
    pub places: Vec<places::Place>,
    /// The shelf is on show this frame.
    pub shelf: bool,
    /// The files on the clipboard were cut: they are drawn fainter until pasted.
    pub cut: Vec<Node>,
}

impl View {
    pub fn new(tailnet: bool, kept: &[std::path::PathBuf]) -> Self {
        Self {
            places: places::all(kept),
            focus_address: Focus::TakeAndSelect,
            tailnet,
            ..Default::default()
        }
    }

    pub fn ask(&mut self, dialog: Dialog, prompt: String) {
        self.dialog = Some(dialog);
        self.prompt = prompt;
        self.second.clear();
        self.on_second = false;
        self.focus_prompt = Focus::TakeAndSelect;
    }

    pub fn open_filter(&mut self, side: Side) {
        self.path = None;
        self.filter = Some(side);
        self.filter_text.clear();
        self.focus_field = Focus::TakeAndSelect;
    }

    pub fn open_path(&mut self, side: Side, text: String) {
        self.filter = None;
        self.path = Some(side);
        self.path_text = text;
        self.focus_field = Focus::TakeAndSelect;
    }

    pub fn name(&mut self, naming: Naming) {
        self.name_text = match naming.what {
            Named::Existing => naming.was.clone(),
            Named::Folder => "untitled folder".into(),
            Named::File => "untitled".into(),
        };
        self.naming = Some(naming);
        self.focus_field = Focus::TakeAndSelect;
    }
}
