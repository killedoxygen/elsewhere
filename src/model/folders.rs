//! The folders that are open. Two are in front, one on each side of the seam; the others
//! stand behind them as tabs. A folder can be on this computer or anywhere a session
//! reaches, and either kind can be on either side.
mod browse;
mod change;
mod clipboard;
mod find;
mod permissions;
mod pictures;
pub use permissions::Review;
mod preview;

pub use change::{BatchEdit, Selection};
pub(super) use clipboard::{Clipboard, Export};
pub use find::Search;
pub use pictures::{Picture, PictureId, Pictures};
pub use preview::{Preview, Versions};

use engine::{Side, transfer::Node};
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
        match (&self.place, &self.folder.path) {
            (Place::Here, Location::Local(path)) => Some(Node::Local(path.clone())),
            (Place::Host(host), Location::Remote(path)) => {
                Some(Node::Remote(host.clone(), path.clone()))
            }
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

pub struct Folders {
    tabs: Vec<Tab>,
    /// The tabs of each side, in the order they stand on its rail.
    order: [Vec<TabId>; 2],
    front: [TabId; 2],
    /// The pane with keyboard focus. A drag identifies its own source.
    pub active: Side,
    next: TabId,
    home: Location,
}

impl Folders {
    /// One folder on this computer on the left, and a question on the right.
    pub fn new(home: Location, here: Location) -> Self {
        let mut left = Tab::new(1, Place::Here, home.clone());
        left.folder.path = here;
        let right = Tab::new(2, Place::Asking, Location::Remote(".".into()));
        Self {
            tabs: vec![left, right],
            order: [vec![1], vec![2]],
            front: [1, 2],
            active: Side::Left,
            next: 3,
            home,
        }
    }

    pub fn tab(&self, id: TabId) -> Option<&Tab> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    pub fn tab_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|tab| tab.id == id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Tab> {
        self.tabs.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Tab> {
        self.tabs.iter_mut()
    }

    pub fn front(&self, side: Side) -> &Tab {
        self.tab(self.front[side as usize])
            .expect("each side has a folder in front")
    }

    pub fn front_mut(&mut self, side: Side) -> &mut Tab {
        let id = self.front[side as usize];
        self.tab_mut(id).expect("each side has a folder in front")
    }

    pub fn is_front(&self, id: TabId) -> bool {
        self.front.contains(&id)
    }

    pub fn side_of(&self, id: TabId) -> Option<Side> {
        [Side::Left, Side::Right]
            .into_iter()
            .find(|&side| self.order[side as usize].contains(&id))
    }

    /// The tabs of one side, in the order they stand on its rail.
    pub fn stack(&self, side: Side) -> impl Iterator<Item = &Tab> {
        self.order[side as usize]
            .iter()
            .filter_map(|&id| self.tab(id))
    }

    pub fn count(&self, side: Side) -> usize {
        self.order[side as usize].len()
    }

    /// The tabs showing a host's folders.
    pub fn on_host<'a>(&'a self, host: &'a str) -> impl Iterator<Item = &'a Tab> {
        self.tabs.iter().filter(move |tab| tab.host() == Some(host))
    }

    /// Stand a new tab after the one in front and bring it forward.
    pub fn open(&mut self, side: Side, place: Place) -> TabId {
        let id = self.next;
        self.next += 1;
        let home = match place {
            Place::Here => self.home.clone(),
            _ => Location::Remote(".".into()),
        };
        self.tabs.push(Tab::new(id, place, home));
        let order = &mut self.order[side as usize];
        let after = order
            .iter()
            .position(|&other| other == self.front[side as usize])
            .map_or(order.len(), |i| i + 1);
        order.insert(after, id);
        self.bring(id);
        id
    }

    /// Bring a tab to the front of its side, and work from that side.
    pub fn bring(&mut self, id: TabId) {
        let Some(side) = self.side_of(id) else { return };
        self.front[side as usize] = id;
        self.active = side;
        if let Some(tab) = self.tab_mut(id) {
            // The folder in front always receives; a tick would say it twice.
            tab.ticked = false;
        }
    }

    /// Take a tab away. A side never goes empty: its last tab is replaced by a question.
    pub fn close(&mut self, id: TabId) -> Option<Tab> {
        let side = self.side_of(id)?;
        let order = &mut self.order[side as usize];
        let at = order.iter().position(|&other| other == id)?;
        order.remove(at);
        if order.is_empty() {
            let fresh = self.next;
            self.next += 1;
            self.tabs
                .push(Tab::new(fresh, Place::Asking, Location::Remote(".".into())));
            self.order[side as usize].push(fresh);
            self.front[side as usize] = fresh;
        } else if self.front[side as usize] == id {
            let neighbour = self.order[side as usize][at.saturating_sub(1)];
            self.front[side as usize] = neighbour;
            if let Some(tab) = self.tab_mut(neighbour) {
                tab.ticked = false;
            }
        }
        let index = self.tabs.iter().position(|tab| tab.id == id)?;
        Some(self.tabs.remove(index))
    }

    /// Move a tab to the front of the other side.
    pub fn cross(&mut self, id: TabId) {
        let Some(side) = self.side_of(id) else { return };
        let other = side.opposite();
        if self.order[side as usize].len() == 1 {
            // Its side would be left with nothing: the two sides trade places instead.
            return self.swap();
        }
        let at = self.order[side as usize]
            .iter()
            .position(|&o| o == id)
            .expect("the tab is on its side");
        self.order[side as usize].remove(at);
        if self.front[side as usize] == id {
            self.front[side as usize] = self.order[side as usize][at.saturating_sub(1)];
        }
        let after = self.order[other as usize]
            .iter()
            .position(|&o| o == self.front[other as usize])
            .map_or(0, |i| i + 1);
        self.order[other as usize].insert(after, id);
        self.bring(id);
    }

    /// Trade the two sides, tabs and all.
    pub fn swap(&mut self) {
        self.order.swap(0, 1);
        self.front.swap(0, 1);
        self.active = self.active.opposite();
    }

    /// The folders that receive what `from` sends: the one in front across the seam, and
    /// any ticked behind it. Each distinct destination receives one copy.
    /// Two tabs can show the same folder, including the source itself.
    pub fn targets(&self, from: Side) -> Vec<&Tab> {
        let across = from.opposite();
        let front = self.front[across as usize];
        let source = self.front(from);
        let mut seen = std::collections::HashSet::from([(source.host(), &source.folder.path)]);
        self.stack(across)
            .filter(|tab| tab.id == front || tab.ticked)
            .filter(|tab| tab.place != Place::Asking && seen.insert((tab.host(), &tab.folder.path)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders() -> Folders {
        let home = Location::Local("/home/sam".into());
        Folders::new(home.clone(), home)
    }

    #[test]
    fn a_new_tab_stands_after_the_front_one_and_comes_forward() {
        let mut f = folders();
        let downloads = f.open(Side::Left, Place::Here);
        let order: Vec<_> = f.stack(Side::Left).map(|t| t.id).collect();
        assert_eq!(order, [1, downloads]);
        assert_eq!(f.front(Side::Left).id, downloads);
        f.bring(1);
        let between = f.open(Side::Left, Place::Here);
        let order: Vec<_> = f.stack(Side::Left).map(|t| t.id).collect();
        assert_eq!(order, [1, between, downloads]);
    }

    #[test]
    fn closing_never_leaves_a_side_empty() {
        let mut f = folders();
        let asked = f.front(Side::Right).id;
        f.close(asked);
        assert_eq!(f.count(Side::Right), 1);
        assert_eq!(f.front(Side::Right).place, Place::Asking);
        assert_ne!(f.front(Side::Right).id, asked);
        let second = f.open(Side::Left, Place::Here);
        f.close(second);
        assert_eq!(f.front(Side::Left).id, 1);
    }

    #[test]
    fn ticked_tabs_behind_receive_too_and_the_front_one_always_does() {
        let mut f = folders();
        let staging = f.open(Side::Right, Place::Host("staging".into()));
        let archive = f.open(Side::Right, Place::Host("archive".into()));
        f.tab_mut(staging).unwrap().ticked = true;
        let to: Vec<_> = f.targets(Side::Left).iter().map(|t| t.id).collect();
        assert_eq!(to, [staging, archive]);
        // Coming forward clears the tick: it would say the same thing twice.
        f.bring(staging);
        assert!(!f.front(Side::Right).ticked);
        let to: Vec<_> = f.targets(Side::Left).iter().map(|t| t.id).collect();
        assert_eq!(to, [staging]);
    }

    #[test]
    fn a_transfer_never_targets_itself_or_the_same_destination_twice() {
        let mut f = folders();
        let other = f.open(Side::Right, Place::Here);
        f.tab_mut(other).unwrap().folder.path = f.front(Side::Left).folder.path.clone();
        assert!(f.targets(Side::Left).is_empty());
        let a = f.open(Side::Right, Place::Host("studio".into()));
        let b = f.open(Side::Right, Place::Host("studio".into()));
        f.tab_mut(a).unwrap().ticked = true;
        assert_eq!(f.targets(Side::Left).len(), 1);
        f.tab_mut(b).unwrap().folder.path = Location::Remote("/other".into());
        assert_eq!(f.targets(Side::Left).len(), 2);
    }

    #[test]
    fn a_tab_crosses_the_seam_or_the_sides_trade_places() {
        let mut f = folders();
        let second = f.open(Side::Left, Place::Here);
        f.cross(second);
        assert_eq!(f.side_of(second), Some(Side::Right));
        assert_eq!(f.front(Side::Right).id, second);
        assert_eq!(f.front(Side::Left).id, 1);
        // The last tab of a side cannot leave it bare.
        f.cross(1);
        assert_eq!(f.side_of(1), Some(Side::Right));
        assert_eq!(f.count(Side::Left), 2);
    }
}
