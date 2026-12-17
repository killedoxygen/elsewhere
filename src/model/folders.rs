//! Open folders and the tab stacks that show them.
mod browse;
mod change;
mod clipboard;
mod export;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "linux")]
pub(super) use wayland::Wayland;
mod find;
mod permissions;
mod pictures;
pub use permissions::Review;
mod preview;
mod stacks;
#[cfg(test)]
mod tests;
pub use stacks::Folders;

pub use change::{BatchEdit, Selection};
pub(super) use clipboard::Clipboard;
pub(super) use export::Export;
pub use find::Search;
pub use pictures::{Picture, PictureId, Pictures};
pub use preview::{Preview, Versions};

use super::{Axis, Direction, PaneId, Tile};
use engine::transfer::Node;
use explorer::{Folder, Location};
use std::{collections::VecDeque, path::PathBuf, time::Instant};

pub type TabId = u64;

/// Where a tab's folder is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// Nowhere yet. The tab asks "Where to?".
    Asking,
    Here,
    /// A host, by the name its session is kept under.
    Host(String),
}

/// What a tab shows in place of files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Waiting for the user to say where.
    Asking,
    /// Reaching the host that was asked for.
    Opening,
    /// Listing a folder.
    Open,
    /// The host stopped answering. The last listing is still shown.
    Lost,
}

/// The "Where to?" question of one tab.
#[derive(Default)]
pub struct Ask {
    /// What has been typed.
    pub address: String,
    /// Why the last attempt did not get there.
    pub error: Option<String>,
    /// When the attempt being waited for began.
    pub started: Option<Instant>,
    /// The highlighted suggestion, once an arrow key has moved it.
    pub cursor: Option<usize>,
    /// The line the transport gave is shown under the sentence about it.
    pub details: bool,
    pub show_hidden_hosts: bool,
    pub show_addresses: bool,
}

pub struct Tab {
    pub id: TabId,
    pub place: Place,
    pub folder: Folder,
    pub ask: Ask,
    /// Also receives what is sent across the seam while it stands behind.
    pub ticked: bool,
    /// The path to show once the host answers.
    pub(super) wanted: Option<String>,
    /// Where to go instead if the first folder cannot be read. Set when that folder was
    /// only remembered, not asked for.
    pub(super) retreat: Option<Location>,
    /// Join this local folder to the first listing as a linked pair.
    pub(super) link: Option<PathBuf>,
    /// Something landed here since the folder was last read.
    pub(super) changed: bool,
    /// Names that just arrived, to mark them for a moment.
    pub arrivals: VecDeque<(String, Instant)>,
    /// When the folder last showed somewhere new.
    pub opened: Option<Instant>,
}

impl Tab {
    fn new(id: TabId, place: Place, home: Location) -> Self {
        Self {
            id,
            place,
            folder: Folder::new(home),
            ask: Ask::default(),
            ticked: false,
            wanted: None,
            retreat: None,
            link: None,
            changed: false,
            arrivals: VecDeque::new(),
            opened: None,
        }
    }

    pub fn host(&self) -> Option<&str> {
        match &self.place {
            Place::Host(host) => Some(host),
            _ => None,
        }
    }

    pub fn is_here(&self) -> bool {
        self.place == Place::Here
    }

    /// The folder as transfers name it. A tab that is still asking has none.
    pub fn node(&self) -> Option<Node> {
        self.node_at(self.folder.path.clone())
    }

    /// Match a destination without cloning every open tab's path.
    pub fn shows(&self, at: &Node) -> bool {
        match (&self.folder.path, at) {
            (Location::Local(path), Node::Local(to)) => self.is_here() && path == to,
            (Location::Remote(path), Node::Remote(host, to)) => {
                self.host() == Some(host) && path == to
            }
            _ => false,
        }
    }

    pub fn row_node(&self, row: usize) -> Option<Node> {
        if row >= self.folder.rows() {
            return None;
        }
        self.node_at(self.folder.location(row))
    }

    pub fn node_at(&self, location: Location) -> Option<Node> {
        match (&self.place, location) {
            (Place::Here, Location::Local(path)) => Some(Node::Local(path)),
            (Place::Host(host), Location::Remote(path)) => Some(Node::Remote(host.clone(), path)),
            _ => None,
        }
    }

    /// A folder finished loading somewhere new. Its rows fade in.
    pub(super) fn arrived_at(&mut self) {
        self.arrivals.clear();
        self.opened = Some(Instant::now());
    }

    pub(super) fn landed(&mut self, name: &str) {
        if self.arrivals.len() == 32 {
            self.arrivals.pop_front();
        }
        self.arrivals.push_back((name.to_owned(), Instant::now()));
    }
}
