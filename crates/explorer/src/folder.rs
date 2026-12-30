//! One open folder: what is in it, in what order, what is chosen, and where it has been.
use crate::{Entry, Kind, Location};
mod index;
mod listing;
mod order;
mod selection;
mod tree;
use index::{Index, Matches};
pub use listing::{Listing, Prepare};
pub use selection::Selection;
use std::{borrow::Cow, collections::HashMap, sync::Arc};
pub use tree::Branch;
use tree::{Spot, Tree, Twig};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Name,
    Size,
    Modified,
    Kind,
}

#[derive(Clone, Copy)]
pub enum Nav {
    Go,
    Back,
    Forward,
    Refresh,
}

/// How a folder is laid out. Each folder remembers its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    List,
    Icons,
    Tree,
    Columns,
}

impl Mode {
    pub const ALL: [Self; 4] = [Self::List, Self::Icons, Self::Tree, Self::Columns];

    pub fn label(self) -> &'static str {
        match self {
            Self::List => "List",
            Self::Icons => "Icons",
            Self::Tree => "Tree",
            Self::Columns => "Columns",
        }
    }
}

/// How many parents the columns layout reads ahead of being asked.
const ANCESTORS: usize = 3;

/// A visible focus or range anchor may have been toggled out of the selection.
struct Marks {
    selected: bool,
    focus: bool,
    anchor: bool,
}

// Include creation time where available, since a removed inode can be reused.
type FileId = ((u64, u64), Option<std::time::SystemTime>);

#[derive(Default)]
struct Chosen {
    names: HashMap<String, Marks>,
    files: HashMap<FileId, Marks>,
}

pub struct Folder {
    pub home: Location,
    pub path: Location,
    pub back: Vec<Location>,
    pub forward: Vec<Location>,
    pub entries: Arc<Vec<Entry>>,
    pub visible: Matches,
    pub selected: Selection,
    index: Index,
    pub focus: Option<usize>,
    pub anchor: Option<usize>,
    pub search: String,
    pub show_hidden: bool,
    pub column: Column,
    pub descending: bool,
    pub folders_first: bool,
    mode: Mode,
    pub loading: bool,
    pub dirty: bool,
    pub generation: u64,
    /// Only reveal a search hit in the listing that was requested for it.
    pub reveal: Option<(u64, String)>,
    pub scroll_to: Option<usize>,
    tree: Tree,
    branches: HashMap<Location, Branch>,
    /// Built only while transfers need to locate names in the displayed order.
    paths: std::sync::OnceLock<HashMap<String, usize>>,
    /// The branches on show were read before the folder was last read.
    stale: bool,
}

/// Without folders first, the entire listing is a single partition.
fn partition<'a>(rows: &[usize], first: bool, entry: impl Fn(usize) -> &'a Entry) -> usize {
    if first {
        rows.partition_point(|&i| entry(i).kind == Kind::Folder)
    } else {
        0
    }
}

fn measure<'a>(bytes: &mut Vec<u128>, entries: impl ExactSizeIterator<Item = &'a Entry>) {
    bytes.clear();
    bytes.reserve(entries.len() + 1);
    let mut total = 0;
    bytes.push(total);
    for entry in entries {
        if entry.kind == Kind::File {
            total += u128::from(entry.size);
        }
        bytes.push(total);
    }
}

/// Map between the displayed and ascending orders. Reversing the folder
/// and file partitions independently is its own inverse.
fn display_row(row: usize, folders: usize, len: usize, descending: bool) -> usize {
    if !descending {
        row
    } else if row < folders {
        folders - 1 - row
    } else {
        len - 1 - (row - folders)
    }
}

impl Folder {
    pub fn new(home: Location) -> Self {
        Self {
            path: home.clone(),
            home,
            back: vec![],
            forward: vec![],
            entries: Default::default(),
            visible: Default::default(),
            selected: Selection::default(),
            index: Index::default(),
            focus: None,
            anchor: None,
            search: String::new(),
            show_hidden: false,
            column: Column::Name,
            descending: false,
            folders_first: true,
            mode: Mode::List,
            loading: false,
            dirty: false,
            generation: 0,
            reveal: None,
            scroll_to: None,
            tree: Tree::default(),
            branches: HashMap::new(),
            paths: Default::default(),
            stale: false,
        }
    }

    /// Read and install in one step, for listings small enough to build where they are shown.
    pub fn loaded(&mut self, nav: Nav, path: Location, entries: Vec<Entry>) {
        let listing = self.prepare(nav).build(&path, entries);
        self.install(nav, path, listing);
    }

    pub fn install(&mut self, nav: Nav, path: Location, listing: Option<Box<Listing>>) {
        self.loading = false;
        let same = self.path == path;
        // What hangs off this folder may have changed with it.
        self.stale |= same;
        let Some(listing) = listing else {
            return;
        };
        // Returning to the parent should leave the folder we just exited
        // selected and visible, even when it is below the first screen.
        let returning =
            (!same && self.path.parent().as_ref() == Some(&path)).then(|| self.path.leaf());
        let kept = if same {
            self.chosen()
        } else {
            Default::default()
        };
        if !same {
            match nav {
                Nav::Go => {
                    self.back.push(self.path.clone());
                    self.forward.clear();
                }
                Nav::Back => {
                    self.back.pop();
                    self.forward.push(self.path.clone());
                }
                Nav::Forward => {
                    self.forward.pop();
                    self.back.push(self.path.clone());
                }
                Nav::Refresh => (),
            }
            self.search.clear();
            self.path = path;
            self.scroll_to = Some(0);
            self.tree.open.clear();
            // A parent read for one folder is still the parent of its neighbour.
            let near = self.ancestors(ANCESTORS);
            self.branches.retain(|at, _| near.contains(at));
        }
        self.index = listing.index;
        self.entries = listing.entries;
        self.visible = listing.visible;
        // The user may have filtered or changed the sort while the server replied.
        self.sort();
        self.choose(kept);
        if let Some(name) = returning
            && let Some(row) = self.find(&name)
        {
            self.select(row, false, false);
            self.scroll_to = Some(row);
        }
    }

    fn chosen(&self) -> Chosen {
        let mut kept = Chosen::default();
        for row in self.selected.iter().chain(self.focus).chain(self.anchor) {
            let marks = Marks {
                selected: self.selected.contains(&row),
                focus: self.focus == Some(row),
                anchor: self.anchor == Some(row),
            };
            let details = self.at(row).details;
            if let Some(id) = details.file_id {
                kept.files.insert((id, details.created), marks);
            } else {
                kept.names.insert(self.relative(row).into_owned(), marks);
            }
        }
        kept
    }

    fn choose(&mut self, kept: Chosen) {
        if kept.names.is_empty() && kept.files.is_empty() {
            return;
        }
        for i in 0..self.rows() {
            let details = self.at(i).details;
            let marks = match details.file_id {
                Some(id) => kept.files.get(&(id, details.created)),
                None => kept.names.get(self.relative(i).as_ref()),
            };
            let Some(marks) = marks else { continue };
            if marks.selected {
                self.toggle(i);
            }
            if marks.focus {
                self.focus = Some(i);
            }
            if marks.anchor {
                self.anchor = Some(i);
            }
        }
    }

    pub fn sort(&mut self) {
        self.index
            .sort(&self.entries, self.column, self.folders_first);
        if self.index.current(&self.search, self.show_hidden) {
            self.clear_selection();
            self.reflow();
        } else {
            self.filter();
        }
    }

    /// Order by a column. Asking for the same one again turns the order round; sizes and
    /// dates start with the largest and the newest.
    pub fn sort_by(&mut self, column: Column) {
        self.descending = if self.column == column {
            !self.descending
        } else {
            matches!(column, Column::Size | Column::Modified)
        };
        self.column = column;
        self.sort();
        self.scroll_to = Some(0);
    }

    pub fn set_descending(&mut self, descending: bool) {
        if self.descending != descending {
            self.descending = descending;
            self.clear_selection();
            self.reflow();
            self.scroll_to = Some(0);
        }
    }

    pub fn set_folders_first(&mut self, first: bool) {
        if self.folders_first != first {
            self.folders_first = first;
            self.sort();
            self.scroll_to = Some(0);
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        // List, icons and columns share row indexes, including selection ranges.
        let remap = (self.nested() || mode == Mode::Tree).then(|| self.chosen());
        self.mode = mode;
        if let Some(kept) = remap {
            self.clear_selection();
            self.reflow();
            self.choose(kept);
        }
        self.scroll_to = self.focus.or(Some(0));
    }

    pub fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        if self.nested() {
            let kept = self.chosen();
            self.filter();
            self.choose(kept);
            self.scroll_to = self.focus;
            return;
        }
        // Remap selected rows to entries in the new visible list.
        let old = std::mem::take(&mut self.visible);
        let folders = old.folders;
        let selected = std::mem::take(&mut self.selected);
        let focus = self.focus;
        let anchor = self.anchor;
        self.filter();
        let remap = |folder: &Self, row| {
            let previous = display_row(row, folders, old.len(), folder.descending);
            let pos = folder.visible.binary_search(&old[previous]).ok()?;
            Some(folder.position(pos))
        };
        self.focus = focus.and_then(|row| remap(self, row));
        self.anchor = anchor.and_then(|row| remap(self, row));
        for row in selected.iter() {
            if let Some(now) = remap(self, row) {
                self.toggle(now);
            }
        }
        self.scroll_to = self.focus;
    }

    pub fn filter(&mut self) {
        self.index.filter(
            &self.entries,
            &mut self.visible,
            &self.search,
            self.show_hidden,
        );
        self.clear_selection();
        self.reflow();
    }

    /// Everything in the folder that the hidden-files choice lets through.
    pub fn total(&self) -> usize {
        self.index.total
    }

    /// How many rows are on show, whatever the layout.
    pub fn rows(&self) -> usize {
        if self.nested() {
            self.tree.rows.len()
        } else {
            self.visible.len()
        }
    }

    /// Rows can sit at different depths. Only the tree does that.
    fn nested(&self) -> bool {
        self.mode == Mode::Tree
    }

    fn position(&self, row: usize) -> usize {
        display_row(
            row,
            self.visible.folders,
            self.visible.len(),
            self.descending,
        )
    }

    // Folder bytes are always zero. In reverse order the file prefix is
    // the total less the suffix of the ascending list.
    fn prefix(&self, end: usize) -> u128 {
        if end == 0 {
            // Before the first listing arrives neither index has been built.
            0
        } else if self.nested() {
            self.tree.bytes[end]
        } else if self.descending && end > self.visible.folders {
            let n = self.visible.len();
            self.visible.bytes[n] - self.visible.bytes[n - (end - self.visible.folders)]
        } else {
            self.visible.bytes[end]
        }
    }

    fn weight(&self, row: usize) -> u128 {
        if self.nested() {
            self.tree.bytes[row + 1] - self.tree.bytes[row]
        } else {
            let i = self.position(row);
            self.visible.bytes[i + 1] - self.visible.bytes[i]
        }
    }

    fn toggle(&mut self, row: usize) {
        self.selected.toggle(row, self.weight(row));
    }

    pub fn clear_selection(&mut self) {
        self.selected = Selection::default();
        self.focus = None;
        self.anchor = None;
    }

    pub fn select(&mut self, row: usize, extend: bool, toggle: bool) {
        if row >= self.rows() {
            return;
        }
        self.focus = Some(row);
        if extend {
            let a = self.anchor.unwrap_or(row);
            let span = a.min(row)..a.max(row) + 1;
            let bytes = self.prefix(span.end) - self.prefix(span.start);
            self.selected = Selection::range(span, bytes);
        } else {
            self.anchor = Some(row);
            if !toggle {
                self.selected = Selection::default();
            }
            self.toggle(row);
        }
    }

    /// The entry of the folder itself at a display position, whatever the layout.
    fn listed(&self, row: usize) -> &Entry {
        self.index
            .entry(&self.entries, self.visible[self.position(row)])
    }

    pub fn at(&self, row: usize) -> &Entry {
        if !self.nested() {
            return self.listed(row);
        }
        match self.tree.rows[row].spot {
            Spot::Root(r) => self.listed(r as usize),
            Spot::Branch { list, index } => &self.tree.lists[list as usize].1[index as usize],
        }
    }

    /// The first row showing this name at the top level.
    pub fn find(&self, name: &str) -> Option<usize> {
        (0..self.rows()).find(|&i| self.depth(i) == 0 && self.at(i).name == name)
    }

    /// The first row at or after `from`, wrapping round, whose name starts with `typed`.
    pub fn jump(&self, typed: &str, from: usize) -> Option<usize> {
        let typed = typed.to_lowercase();
        let n = self.rows();
        (0..n)
            .map(|i| (from + i) % n)
            .find(|&i| self.at(i).name.to_lowercase().starts_with(&typed))
    }

    pub fn selection(&self) -> impl Iterator<Item = &Entry> {
        self.selected.iter().map(|i| self.at(i))
    }

    /// A selected folder already includes its descendants. Use the actual
    /// tree links so a large selection never scans every folder for every file.
    pub fn selected_roots(&self) -> impl Iterator<Item = usize> + '_ {
        self.selected.iter().filter(|&i| {
            let mut parent = self.parent_row(i);
            while let Some(p) = parent {
                if self.selected.contains(&p) {
                    return false;
                }
                parent = self.parent_row(p);
            }
            true
        })
    }

    /// Selected roots in display order, with paths relative to this folder.
    pub fn iter_selected_paths(&self) -> impl Iterator<Item = (String, &Entry)> {
        self.selected_roots()
            .map(|i| (self.relative(i).into_owned(), self.at(i)))
    }

    /// The selected entries with their paths under this folder.
    pub fn selected_paths(&self) -> Vec<(String, &Entry)> {
        self.iter_selected_paths().collect()
    }

    pub fn select_all(&mut self) {
        let n = self.rows();
        self.selected = Selection::range(0..n, self.prefix(n));
    }

    pub fn selected_bytes(&self) -> u64 {
        self.selected.bytes()
    }

    /// Where an entry that is not listed yet would be shown, as a top-level position.
    pub fn slot(&self, incoming: &Entry) -> usize {
        let (mut low, mut high) = (0, self.visible.len());
        while low < high {
            let middle = (low + high) / 2;
            let listed = self.listed(middle);
            if self.shown_before(listed, incoming) {
                low = middle + 1
            } else {
                high = middle
            }
        }
        low
    }

    /// The row a top-level position is drawn on.
    pub fn row_of(&self, position: usize) -> usize {
        if self.nested() {
            self.tree
                .roots
                .get(position)
                .map_or(self.tree.rows.len(), |&row| row as usize)
        } else {
            position
        }
    }
}

/// The tree: folders opened in place.
impl Folder {
    pub fn depth(&self, row: usize) -> usize {
        if self.nested() {
            usize::from(self.tree.rows[row].depth)
        } else {
            0
        }
    }

    /// The destination shared by Paste, New file and New folder.
    pub fn insertion_parent(&self) -> Option<usize> {
        let row = self.focus.filter(|&row| row < self.rows())?;
        if self.unfolded(row) == Some(true) {
            Some(row)
        } else {
            self.parent_row(row)
        }
    }

    /// Locate an already visible entry without mistaking a namesake in another folder.
    pub fn displayed(&self, relative: &str) -> Option<usize> {
        self.paths
            .get_or_init(|| {
                (0..self.rows())
                    .map(|i| (self.relative(i).into_owned(), i))
                    .collect()
            })
            .get(relative)
            .copied()
    }

    /// Never show a placeholder at the root for a file inside a closed branch.
    pub fn shows_arrival(&self, under: Option<&Location>, name: &str) -> bool {
        if !self.show_hidden && name.starts_with('.') {
            return false;
        }
        if let Some(parent) = under {
            return self.nested()
                && self.tree.open.contains(parent)
                && self.tree.lists.iter().any(|(at, _)| at == parent);
        }
        self.search.is_empty() || name.to_lowercase().contains(&self.search.to_lowercase())
    }

    /// The row of the folder this row is inside.
    pub fn parent_row(&self, row: usize) -> Option<usize> {
        self.nested()
            .then(|| self.tree.rows[row].parent)
            .flatten()
            .map(|parent| parent as usize)
    }

    /// The folder a row is listed in.
    fn container(&self, row: usize) -> &Location {
        match (self.nested(), self.tree.rows.get(row).map(|twig| twig.spot)) {
            (true, Some(Spot::Branch { list, .. })) => &self.tree.lists[list as usize].0,
            _ => &self.path,
        }
    }

    pub fn location(&self, row: usize) -> Location {
        self.container(row).child(&self.at(row).name)
    }

    /// The row's path under this folder: its name, or several names joined by slashes.
    pub fn relative(&self, row: usize) -> Cow<'_, str> {
        let name = &self.at(row).name;
        let Some(parent) = self.parent_row(row) else {
            return Cow::Borrowed(name);
        };
        Cow::Owned(format!("{}/{name}", self.relative(parent)))
    }

    /// Whether a folder row is open in place. `None` for anything that cannot be.
    pub fn unfolded(&self, row: usize) -> Option<bool> {
        (self.nested() && row < self.rows() && self.at(row).kind == Kind::Folder)
            .then(|| self.tree.open.contains(&self.location(row)))
    }

    /// Open or close a folder row in place. The host reads what [`Folder::wanted`] then asks for.
    pub fn unfold(&mut self, row: usize, open: bool) {
        if self.unfolded(row).is_none_or(|now| now == open) {
            return;
        }
        let at = self.location(row);
        let kept = self.chosen();
        if open {
            self.tree.open.insert(at);
        } else {
            // Closing a folder closes what was open inside it.
            let inside = format!("{}/", at.label());
            self.tree
                .open
                .retain(|other| *other != at && !other.label().starts_with(&inside));
        }
        self.clear_selection();
        self.reflow();
        self.choose(kept);
        if self.focus.is_none() && row < self.rows() {
            self.focus = Some(row);
        }
    }

    /// A read branch's entries as positions in this folder's order. Kept between frames:
    /// a parent listing can be long, and a column scrolls through it.
    pub fn branch_order(&self, at: &Location) -> Option<Arc<Vec<usize>>> {
        match self.branch(at)? {
            Branch::Ready(list) => Some(list.order.clone()),
            _ => None,
        }
    }

    /// Whether one entry is shown before another among the entries of one folder.
    pub fn shown_before(&self, a: &Entry, b: &Entry) -> bool {
        self.display_order(a, b).is_lt()
    }

    pub(crate) fn display_order(&self, a: &Entry, b: &Entry) -> std::cmp::Ordering {
        // Descending reverses each group, never the folders-first rule.
        let order = order::compare(a, b, self.column, self.folders_first);
        let same_group =
            !self.folders_first || (a.kind == Kind::Folder) == (b.kind == Kind::Folder);
        if self.descending && same_group {
            order.reverse()
        } else {
            order
        }
    }

    /// Where something not listed yet would be shown inside a folder opened in the tree:
    /// the row it would take, and how deep that is. `None` when that folder is not open.
    pub fn row_under(&self, container: &Location, incoming: &Entry) -> Option<(usize, usize)> {
        if !self.nested() {
            return None;
        }
        let parent = (0..self.rows())
            .find(|&row| self.unfolded(row) == Some(true) && &self.location(row) == container)?;
        let depth = self.depth(parent) + 1;
        let mut after = parent + 1;
        for row in parent + 1..self.rows() {
            if self.depth(row) < depth {
                break;
            }
            after = row + 1;
            if self.depth(row) == depth && self.shown_before(incoming, self.at(row)) {
                return Some((row, depth));
            }
        }
        Some((after, depth))
    }

    /// Lay the tree's rows out again after anything that changes them.
    fn reflow(&mut self) {
        self.paths.take();
        for branch in self.branches.values_mut() {
            branch.sort(
                self.column,
                self.folders_first,
                self.show_hidden,
                self.descending,
            );
        }
        self.tree.rows.clear();
        self.tree.bytes.clear();
        self.tree.lists.clear();
        self.tree.roots.clear();
        if !self.nested() {
            return;
        }
        let mut rows = Vec::with_capacity(self.visible.len());
        let mut lists = Vec::new();
        let mut roots = Vec::with_capacity(self.visible.len());
        for position in 0..self.visible.len() {
            let row = rows.len() as u32;
            roots.push(row);
            rows.push(Twig {
                depth: 0,
                parent: None,
                spot: Spot::Root(position as u32),
            });
            let entry = self.listed(position);
            if entry.kind == Kind::Folder {
                self.hang(self.path.child(&entry.name), row, 1, &mut rows, &mut lists);
            }
        }
        self.tree.rows = rows;
        self.tree.lists = lists;
        self.tree.roots = roots;
        let mut bytes = std::mem::take(&mut self.tree.bytes);
        measure(&mut bytes, (0..self.rows()).map(|row| self.at(row)));
        self.tree.bytes = bytes;
    }

    /// Add an open folder's entries under its row, and under them whatever is open inside.
    fn hang(
        &self,
        at: Location,
        parent: u32,
        depth: u16,
        rows: &mut Vec<Twig>,
        lists: &mut Vec<(Location, Arc<Vec<Entry>>)>,
    ) {
        if !self.tree.open.contains(&at) {
            return;
        }
        let Some(Branch::Ready(branch)) = self.branches.get(&at) else {
            return;
        };
        let list = lists.len() as u32;
        let entries = &branch.entries;
        lists.push((at.clone(), entries.clone()));
        for &index in branch.order.iter() {
            let row = rows.len() as u32;
            rows.push(Twig {
                depth,
                parent: Some(parent),
                spot: Spot::Branch {
                    list,
                    index: index as u32,
                },
            });
            let entry = &entries[index];
            if entry.kind == Kind::Folder {
                self.hang(at.child(&entry.name), row, depth + 1, rows, lists);
            }
        }
    }
}

/// Listings of folders other than the one in front.
impl Folder {
    /// The parents of this folder, nearest last, no more than `most` of them.
    pub fn ancestors(&self, most: usize) -> Vec<Location> {
        let mut above = Vec::new();
        let mut at = self.path.parent();
        while let Some(parent) = at
            && above.len() < most
        {
            at = parent.parent();
            above.push(parent);
        }
        above.reverse();
        above
    }

    /// Whether opening a row goes into it.
    pub fn steps_into(&self, row: usize) -> bool {
        self.at(row)
            .leads_inside(matches!(self.path, Location::Local(_)))
    }

    /// The one selected folder, which the columns layout shows the inside of.
    pub fn peek(&self) -> Option<Location> {
        if self.mode != Mode::Columns || self.selected.len() != 1 {
            return None;
        }
        let row = self.selected.iter().next()?;
        self.steps_into(row).then(|| self.location(row))
    }

    /// Other folders whose contents this layout shows.
    pub fn shown_branches(&self) -> Vec<Location> {
        match self.mode {
            Mode::Tree => self.tree.open.iter().cloned().collect(),
            Mode::Columns => {
                let mut near = self.ancestors(ANCESTORS);
                near.extend(self.peek());
                near
            }
            Mode::List | Mode::Icons => Vec::new(),
        }
    }

    /// The listings this layout shows and nobody has asked for yet. They count as being
    /// read from now on: read each and hand it to [`Folder::supply`].
    pub fn wanted(&mut self) -> Vec<Location> {
        let mut wanted = self.shown_branches();
        // After a refresh everything on show is read again, and stays drawn meanwhile.
        let again = std::mem::take(&mut self.stale);
        wanted.retain(|at| again || !self.branches.contains_key(at));
        for at in &wanted {
            self.branches.entry(at.clone()).or_insert(Branch::Reading);
        }
        wanted
    }

    /// Ask for one more listing, whatever the layout. True when it has to be read.
    pub fn want(&mut self, at: Location) -> bool {
        match self.branches.entry(at) {
            std::collections::hash_map::Entry::Occupied(_) => false,
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(Branch::Reading);
                true
            }
        }
    }

    pub fn supply(&mut self, at: Location, listing: Result<Vec<Entry>, String>) {
        let branch = match listing {
            Ok(entries) => Branch::Ready(order::BranchListing::new(entries)),
            Err(why) => Branch::Failed(why),
        };
        self.branches.insert(at, branch);
        if !self.nested() {
            // Only the order of the new branch is needed: no rows move.
            return self.reflow();
        }
        let kept = self.chosen();
        let focus = self.focus;
        self.clear_selection();
        self.reflow();
        self.choose(kept);
        if self.focus.is_none() {
            self.focus = focus.filter(|&row| row < self.rows());
        }
    }

    pub fn branch(&self, at: &Location) -> Option<&Branch> {
        self.branches.get(at)
    }
}

#[cfg(test)]
mod tests;
