//! What the window remembers between frames. None of it is the model's.
use super::words::places;
use crate::model::PaneId;
use crate::model::{Selection, TabId};
use engine::transfer::Node;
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
    Preview(PaneId, Node),
    /// The same name on both sides, and which of the two is being looked at.
    Versions(crate::model::Versions, engine::Side),
    Info(Arc<Selection>),
    Install,
    Review {
        source: engine::Side,
        both: bool,
    },
    /// Change part of several names at once.
    Rename(Arc<Selection>),
    Sites,
    SiteAddress(Option<u64>),
    SiteName(Option<u64>, String),
    ForgetSite(u64),
    ImportSites(engine::book::sites::Import),
    Edits,
    Delete(Arc<Selection>),
    /// Closing these tabs would pause transfers on one or more hosts.
    Leave(crate::model::Closing),
    /// Closing the window would stop what is crossing.
    Quit {
        restart: bool,
    },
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

/// A tab has room for either a path or a filter. Naming a row can
/// temporarily take the keyboard without losing the tab's draft.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RailField {
    Filter,
    Path,
}

impl RailField {
    pub fn hint(self) -> &'static str {
        match self {
            Self::Filter => "Filter this folder",
            Self::Path => "Path or ~/folder",
        }
    }
}

pub type ActiveInput<'a> = (Field, &'a str, &'a mut Focus, &'static str);

#[derive(Default)]
pub struct Draft {
    pub text: String,
    pub focus: Focus,
}

impl Draft {
    fn selected(text: String) -> Self {
        Self {
            text,
            focus: Focus::TakeAndSelect,
        }
    }

    pub fn input(&mut self, field: Field, hint: &'static str) -> ActiveInput<'_> {
        (field, &self.text, &mut self.focus, hint)
    }
}

/// The one text field that has the keyboard.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Placement,
    /// The "Where to?" field of a tab that is asking.
    Address(TabId),
    Rail(PaneId, RailField),
    Find(TabId),
    /// A name being typed in a row.
    Name(TabId),
    /// Search and inline edits belong to the Settings page.
    SettingsSearch,
    Preference,
    /// The field of the open sheet.
    Prompt,
    /// The second field of a sheet that has two.
    Second,
}

/// A menu that is open, and what it is about.
#[derive(Clone, Copy)]
pub enum Menu {
    Trash(usize),
    Workspace(PaneId),
    Panes(PaneId),
    Placement,
    Destination(TabId),
    Review(u64),
    SavedEdit(u64),
    Navigate {
        side: PaneId,
        include_back: bool,
    },
    /// What to do with everything that is crossing.
    Transfers,
    Protocols,
    /// One tab: its place, and what can be done with the tab.
    Tab(TabId),
    /// The tabs that did not fit on one side's rail.
    Tabs(PaneId),
    /// Layout and visibility options for one pane.
    View(PaneId),
    /// Rail actions are available even if a pane has no open folder.
    More(PaneId),
    /// Commands for the folder in front on one side.
    Folder(PaneId),
    /// The selection of one side, from the row that was clicked.
    File(PaneId, usize),
    /// Both folders: compare, save as a pair, swap, browse together.
    Pair,
    RemovePair(usize),
    Pin(usize),
    /// Siblings of the current folder.
    Beside(PaneId),
    /// Where the folder on one side has been.
    Past(PaneId),
    /// The ways to order the folder on one side.
    Order(PaneId),
}

#[derive(Default)]
pub struct View {
    /// The list of everything crossing is open.
    pub transfers: bool,
    pub dialog: Option<Dialog>,
    /// Text in the open sheet's field, and in its second field.
    pub prompt: Draft,
    pub second: String,
    pub on_second: bool,
    pub rail: Option<(PaneId, RailField)>,
    pub rail_input: Draft,
    pub naming: Option<Naming>,
    pub name_input: Draft,
    /// Hand the "Where to?" field the keyboard on the next frame.
    pub focus_address: Focus,
    pub focus_find: Focus,
    /// The user asked to see tailnet devices. Nothing is read from Tailscale before that.
    pub tailnet: bool,
    /// Show the focused pane alone without changing the saved splits.
    pub zoom: bool,
    pub places: Vec<places::Place>,
    /// Explicit disclosure choices, keyed by connection address.
    pub expanded: std::collections::HashMap<String, bool>,
    /// The shelf is on show this frame.
    pub shelf: bool,
    pub corner_hovered: bool,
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
        self.prompt = Draft::selected(prompt);
        self.second.clear();
        self.on_second = false;
    }

    pub fn edit_rail(&mut self, side: PaneId, field: RailField, text: String) {
        self.rail = Some((side, field));
        self.rail_input = Draft::selected(text);
    }

    pub fn name(&mut self, naming: Naming) {
        self.name_input = Draft::selected(match naming.what {
            Named::Existing => naming.was.clone(),
            Named::Folder => "untitled folder".into(),
            Named::File => "untitled".into(),
        });
        self.naming = Some(naming);
    }
}
