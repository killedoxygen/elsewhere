//! Stable identities, focus and tab order. Geometry belongs to the split tree.
use super::{Axis, Direction, Location, PaneId, Place, Tab, TabId, Tile};

#[derive(Default)]
struct Stack {
    order: Vec<TabId>,
    front: TabId,
}

pub struct Folders {
    tabs: Vec<Tab>,
    stacks: std::collections::HashMap<PaneId, Stack>,
    pub tree: Tile,
    pub active: PaneId,
    pub(in crate::model) previous: Option<PaneId>,
    next: TabId,
    next_pane: usize,
    home: Location,
    /// The empty workspace can accept an address without opening any tabs.
    start: Tab,
}

impl Folders {
    pub fn new(home: Location, here: Location) -> Self {
        let mut folders = Self {
            tabs: Vec::new(),
            stacks: Default::default(),
            tree: Tile::Pane(PaneId::FIRST),
            active: PaneId::FIRST,
            previous: None,
            next: 1,
            next_pane: 1,
            home,
            start: Self::welcome(),
        };
        folders.stacks.insert(PaneId::FIRST, Stack::default());
        folders.open(PaneId::FIRST, Place::Here);
        folders.front_mut(PaneId::FIRST).folder.path = here;
        folders
    }

    pub(in crate::model) fn restore_layout(&mut self, tree: Tile) {
        self.tabs.clear();
        self.stacks = tree
            .panes()
            .into_iter()
            .map(|p| (p, Stack::default()))
            .collect();
        self.next_pane = self.stacks.keys().map(|p| p.0).max().unwrap() + 1;
        self.active = tree.first();
        self.previous = None;
        self.tree = tree;
        self.next = 1;
    }

    fn welcome() -> Tab {
        Tab::new(0, Place::Asking, Location::Remote(".".into()))
    }

    pub fn empty(&self) -> bool {
        self.tabs.is_empty()
    }

    pub fn panes(&self) -> Vec<PaneId> {
        self.tree.panes()
    }

    pub fn preferred(&self) -> impl Iterator<Item = PaneId> {
        let active = self.active;
        std::iter::once(active).chain(self.panes().into_iter().filter(move |p| *p != active))
    }

    pub fn fronts(&self) -> impl Iterator<Item = (PaneId, &Tab)> {
        self.panes()
            .into_iter()
            .map(|side| (side, self.front(side)))
    }

    /// Prefer a connection or an empty picker over replacing a local listing.
    pub fn connection_pane(&self) -> PaneId {
        self.fronts()
            .find_map(|(side, tab)| (!tab.is_here()).then_some(side))
            .unwrap_or(self.active)
    }

    pub fn showing(&self, at: &super::Node) -> Option<&Tab> {
        self.iter().find(|tab| tab.shows(at))
    }

    pub fn pane_count(&self) -> usize {
        self.stacks.len()
    }

    pub fn multiple(&self) -> bool {
        self.stacks.len() > 1
    }

    pub fn focus(&mut self, pane: PaneId) {
        if pane != self.active && self.stacks.contains_key(&pane) {
            self.previous = Some(self.active);
            self.active = pane;
        }
    }

    pub fn cycle(&self, reverse: bool) -> PaneId {
        let panes = self.panes();
        let at = panes
            .iter()
            .position(|p| *p == self.active)
            .unwrap_or_default();
        let step = if reverse { panes.len() - 1 } else { 1 };
        panes[(at + step) % panes.len()]
    }

    /// Pair operations use the most recently focused other pane. A change
    /// of focus within that pair never reverses the comparison columns.
    pub fn other(&self, pane: PaneId) -> Option<PaneId> {
        if self.active != pane {
            Some(self.active)
        } else {
            self.previous
        }
    }

    pub fn pair(&self) -> [PaneId; 2] {
        let a = self.active;
        let b = self.previous.unwrap_or(a);
        if self.panes().into_iter().find(|p| *p == a || *p == b) == Some(a) {
            [a, b]
        } else {
            [b, a]
        }
    }

    pub fn side(&self, pane: PaneId) -> engine::Side {
        if self.pair()[0] == pane {
            engine::Side::Left
        } else {
            engine::Side::Right
        }
    }

    pub fn member(&self, side: engine::Side) -> PaneId {
        self.pair()[side as usize]
    }

    /// A preview has exactly one incoming tab. With no existing tab the
    /// incoming one occupies the whole window, just as it will on commit.
    pub fn preview_split(&self, pane: PaneId, edge: Direction) -> (Tile, PaneId) {
        let mut tree = self.tree.clone();
        let target = if self.empty() {
            pane
        } else {
            let next = PaneId(self.next_pane);
            assert!(tree.split(pane, next, edge));
            next
        };
        (tree, target)
    }

    pub fn split(&mut self, pane: PaneId, axis: Axis) -> PaneId {
        self.place(pane, pane, axis.into())
    }

    /// The tab owns its space. Creating one tab can split one existing
    /// stack, regardless of how many steps led to the chosen edge.
    pub fn place(&mut self, source: PaneId, pane: PaneId, edge: Direction) -> PaneId {
        let first = self.empty();
        let id = self.open(pane, Place::Asking);
        if first {
            let question = std::mem::take(&mut self.start.ask);
            self.front_mut(pane).ask = question;
            return pane;
        }
        self.split_off(id, edge);
        self.previous = Some(source);
        self.active
    }

    /// A split needs a tab for both children. Closing or moving the last
    /// tab out of any stack collapses that leaf in detach.
    pub fn split_off(&mut self, tab: TabId, edge: impl Into<Direction>) {
        let Some(pane) = self.side_of(tab) else {
            return;
        };
        if self.count(pane) < 2 {
            return;
        }
        let (tree, new) = self.preview_split(pane, edge.into());
        self.detach(pane, tab);
        self.tree = tree;
        self.next_pane += 1;
        self.stacks.insert(
            new,
            Stack {
                order: vec![tab],
                front: tab,
            },
        );
        self.focus(pane);
        self.bring(tab);
    }

    pub fn ensure_other(&mut self, pane: PaneId) -> PaneId {
        // A saved pair explicitly requests two tabs, even from the welcome page.
        if self.empty() {
            self.open(pane, Place::Asking);
        }
        self.other(pane)
            .unwrap_or_else(|| self.split(pane, Axis::Columns))
    }

    pub fn join(&mut self) {
        let front = self.front(self.active).id;
        let order: Vec<_> = self
            .panes()
            .into_iter()
            .flat_map(|id| self.stacks.remove(&id).unwrap().order)
            .collect();
        self.tree = Tile::Pane(self.active);
        self.stacks.insert(self.active, Stack { order, front });
        self.previous = None;
        for tab in &mut self.tabs {
            tab.ticked = false;
        }
    }

    // IDs increase on insertion. Moving tabs only changes each stack's order.
    fn tab_index(&self, id: TabId) -> Option<usize> {
        self.tabs.binary_search_by_key(&id, |tab| tab.id).ok()
    }

    pub fn tab(&self, id: TabId) -> Option<&Tab> {
        if id == 0 && self.empty() {
            return Some(&self.start);
        }
        self.tabs.get(self.tab_index(id)?)
    }

    pub fn tab_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        if id == 0 && self.empty() {
            return Some(&mut self.start);
        }
        let index = self.tab_index(id)?;
        self.tabs.get_mut(index)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Tab> {
        self.tabs.iter()
    }
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Tab> {
        self.tabs.iter_mut()
    }
    pub fn front(&self, pane: PaneId) -> &Tab {
        self.tab(self.stacks[&pane].front)
            .expect("a pane has a front or the welcome page")
    }
    pub fn front_mut(&mut self, pane: PaneId) -> &mut Tab {
        let id = self.stacks[&pane].front;
        self.tab_mut(id)
            .expect("a pane has a front or the welcome page")
    }
    pub fn is_front(&self, id: TabId) -> bool {
        self.stacks.values().any(|s| s.front == id)
    }
    pub fn side_of(&self, id: TabId) -> Option<PaneId> {
        self.stacks
            .iter()
            .find_map(|(p, s)| (s.front == id || s.order.contains(&id)).then_some(*p))
    }
    pub fn stack(&self, pane: PaneId) -> impl Iterator<Item = &Tab> {
        self.stacks[&pane]
            .order
            .iter()
            .filter_map(|&id| self.tab(id))
    }
    pub fn front_index(&self, pane: PaneId) -> Option<usize> {
        let stack = &self.stacks[&pane];
        stack.order.iter().position(|&id| id == stack.front)
    }
    pub fn count(&self, pane: PaneId) -> usize {
        self.stacks[&pane].order.len()
    }

    pub fn on_host<'a>(&'a self, host: &'a str) -> impl Iterator<Item = &'a Tab> {
        self.tabs.iter().filter(move |tab| tab.host() == Some(host))
    }

    pub fn host_tab(&self, host: &str) -> Option<TabId> {
        let active = self.front(self.active).id;
        self.on_host(host)
            .min_by_key(|t| (t.id != active, !self.is_front(t.id)))
            .map(|t| t.id)
    }

    pub fn open(&mut self, pane: PaneId, place: Place) -> TabId {
        let id = self.next;
        self.next += 1;
        let home = match place {
            Place::Here => self.home.clone(),
            _ => Location::Remote(".".into()),
        };
        self.tabs.push(Tab::new(id, place, home));
        let after = self.front_index(pane).map_or(0, |i| i + 1);
        let stack = self.stacks.get_mut(&pane).unwrap();
        stack.order.insert(after, id);
        stack.front = id;
        self.focus(pane);
        id
    }

    pub fn bring(&mut self, id: TabId) {
        let Some(pane) = self.side_of(id) else { return };
        self.focus(pane);
        self.stacks.get_mut(&pane).unwrap().front = id;
        self.front_mut(pane).ticked = false;
    }

    fn detach(&mut self, pane: PaneId, id: TabId) {
        let stack = self.stacks.get_mut(&pane).unwrap();
        let at = stack.order.iter().position(|&item| item == id).unwrap();
        stack.order.remove(at);
        if stack.order.is_empty() {
            if let Some(neighbour) = self.tree.remove(pane) {
                self.stacks.remove(&pane);
                if self.active == pane {
                    self.active = neighbour;
                }
                if self.previous == Some(pane) || self.previous == Some(self.active) {
                    self.previous = self.panes().into_iter().find(|p| *p != self.active);
                }
            } else {
                stack.front = 0;
                self.start = Self::welcome();
            }
        } else if stack.front == id {
            stack.front = stack.order[at.saturating_sub(1)];
            self.front_mut(pane).ticked = false;
        }
    }

    pub fn close(&mut self, id: TabId) -> Option<Tab> {
        let index = self.tab_index(id)?;
        self.detach(self.side_of(id)?, id);
        Some(self.tabs.remove(index))
    }

    pub fn move_to(&mut self, id: TabId, to: PaneId) {
        let Some(pane) = self.side_of(id) else { return };
        if pane == to || id == 0 || !self.stacks.contains_key(&to) {
            return;
        }
        self.detach(pane, id);
        self.stacks.get_mut(&to).unwrap().order.push(id);
        self.bring(id);
    }

    pub fn cross(&mut self, id: TabId) {
        let Some(pane) = self.side_of(id) else { return };
        if let Some(other) = self.other(pane) {
            if self.count(pane) == 1 {
                self.tree.swap(pane, other)
            } else {
                self.move_to(id, other)
            }
        }
    }

    pub fn swap(&mut self) {
        if let Some(other) = self.previous {
            self.tree.swap(self.active, other)
        }
    }

    /// The folders that receive what `from` sends: the one in front across the seam, and
    /// any ticked behind it. Each distinct destination receives one copy.
    /// Two tabs can show the same folder, including the source itself.
    pub fn targets(&self, from: PaneId) -> Vec<&Tab> {
        let Some(across) = self.other(from) else {
            return vec![];
        };
        self.destinations(from, across)
    }

    pub fn destinations(&self, from: PaneId, across: PaneId) -> Vec<&Tab> {
        if from == across {
            return vec![];
        }
        let front = self.front(across).id;
        let source = self.front(from);
        let mut seen = std::collections::HashSet::from([(source.host(), &source.folder.path)]);
        self.stack(across)
            .filter(|tab| tab.id == front || tab.ticked)
            .filter(|tab| tab.place != Place::Asking && seen.insert((tab.host(), &tab.folder.path)))
            .collect()
    }
}
