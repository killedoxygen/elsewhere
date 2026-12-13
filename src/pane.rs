use crate::files::{Entry, Kind, Location};
mod index;
mod listing;
pub use listing::{Listing, Prepare};
mod selection;
use index::{Index, Matches};
use selection::Selection;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Local,
    Remote,
}

impl Side {
    pub fn opposite(self) -> Self {
        match self {
            Self::Local => Self::Remote,
            Self::Remote => Self::Local,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Name,
    Size,
    Modified,
}

#[derive(Clone, Copy)]
pub enum Nav {
    Go,
    Back,
    Forward,
    Refresh,
}

pub struct Pane {
    pub home: Location,
    pub path: Location,
    pub back: Vec<Location>,
    pub forward: Vec<Location>,
    pub entries: std::sync::Arc<Vec<Entry>>,
    pub visible: Matches,
    pub selected: Selection,
    index: Index,
    pub focus: Option<usize>,
    pub anchor: Option<usize>,
    pub search: String,
    pub show_hidden: bool,
    pub column: Column,
    pub descending: bool,
    pub loading: bool,
    pub dirty: bool,
    pub generation: u64,
    /// Only reveal a search hit in the listing that was requested for it.
    pub reveal: Option<(u64, String)>,
    pub scroll_to: Option<usize>,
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

impl Pane {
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
            loading: false,
            dirty: false,
            generation: 0,
            reveal: None,
            scroll_to: None,
        }
    }

    #[cfg(test)]
    pub fn loaded(&mut self, nav: Nav, path: Location, entries: Vec<Entry>) {
        let listing = self.prepare(nav).build(&path, entries);
        self.install(nav, path, listing);
    }

    pub fn install(&mut self, nav: Nav, path: Location, listing: Option<Box<Listing>>) {
        self.loading = false;
        let Some(listing) = listing else {
            return;
        };
        let same = self.path == path;
        let selection = if same {
            self.selected
                .iter()
                .map(|i| {
                    (
                        self.at(i).name.clone(),
                        (self.focus == Some(i), self.anchor == Some(i)),
                    )
                })
                .collect::<std::collections::HashMap<_, _>>()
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
        }
        self.index = listing.index;
        self.entries = listing.entries;
        self.visible = listing.visible;
        // The user may have filtered or changed the sort while the server replied.
        self.sort();
        if !selection.is_empty() {
            for i in 0..self.visible.len() {
                if let Some(&(focus, anchor)) = selection.get(&self.at(i).name) {
                    self.toggle(i);
                    if focus {
                        self.focus = Some(i);
                    }
                    if anchor {
                        self.anchor = Some(i);
                    }
                }
            }
        }
    }

    pub fn sort(&mut self) {
        self.index.sort(&self.entries, self.column);
        if self.index.current(&self.search, self.show_hidden) {
            self.clear_selection();
        } else {
            self.filter();
        }
    }

    pub fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        // Remap selected rows to entries in the new visible list.
        let old = std::mem::take(&mut self.visible);
        let folders = old.folders;
        let selected = std::mem::take(&mut self.selected);
        let focus = self.focus;
        let anchor = self.anchor;
        self.filter();
        for row in selected.iter() {
            let previous = display_row(row, folders, old.len(), self.descending);
            if let Ok(pos) = self.visible.binary_search(&old[previous]) {
                let now = self.position(pos);
                self.toggle(now);
                if focus == Some(row) {
                    self.focus = Some(now);
                }
                if anchor == Some(row) {
                    self.anchor = Some(now);
                }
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
    }

    pub fn total(&self) -> usize {
        self.index.total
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
        if self.descending && end > self.visible.folders {
            let n = self.visible.len();
            self.visible.bytes[n] - self.visible.bytes[n - (end - self.visible.folders)]
        } else {
            self.visible.bytes[end]
        }
    }
    fn toggle(&mut self, row: usize) {
        let i = self.position(row);
        self.selected
            .toggle(row, self.visible.bytes[i + 1] - self.visible.bytes[i]);
    }

    pub fn clear_selection(&mut self) {
        self.selected = Selection::default();
        self.focus = None;
        self.anchor = None;
    }

    pub fn select(&mut self, row: usize, extend: bool, toggle: bool) {
        if row >= self.visible.len() {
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

    pub fn at(&self, row: usize) -> &Entry {
        self.index
            .entry(&self.entries, self.visible[self.position(row)])
    }

    pub fn selection(&self) -> impl Iterator<Item = &Entry> {
        self.selected.iter().map(|i| self.at(i))
    }

    pub fn select_all(&mut self) {
        let n = self.visible.len();
        self.selected =
            Selection::range(0..n, self.visible.bytes.last().copied().unwrap_or_default());
    }

    pub fn selected_bytes(&self) -> u64 {
        self.selected.bytes()
    }
}

#[cfg(test)]
mod tests;
