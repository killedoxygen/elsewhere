use crate::files::{Entry, Kind, Location};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Local,
    Remote,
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
    pub entries: Vec<Entry>,
    pub visible: Vec<usize>,
    pub selected: BTreeSet<usize>,
    pub focus: Option<usize>,
    pub anchor: Option<usize>,
    pub search: String,
    pub column: Column,
    pub descending: bool,
    pub loading: bool,
    pub dirty: bool,
    pub generation: u64,
    pub scroll_to: Option<usize>,
}

impl Pane {
    pub fn new(home: Location) -> Self {
        Self {
            path: home.clone(),
            home,
            back: vec![],
            forward: vec![],
            entries: vec![],
            visible: vec![],
            selected: BTreeSet::new(),
            focus: None,
            anchor: None,
            search: String::new(),
            column: Column::Name,
            descending: false,
            loading: false,
            dirty: false,
            generation: 0,
            scroll_to: None,
        }
    }

    pub fn loaded(&mut self, nav: Nav, path: Location, entries: Vec<Entry>, hidden: bool) {
        let same = self.path == path;
        let selection = if same {
            self.selected
                .iter()
                .map(|&i| {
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
        self.entries = entries;
        self.loading = false;
        self.sort(hidden);
        if !selection.is_empty() {
            for (i, &index) in self.visible.iter().enumerate() {
                if let Some(&(focus, anchor)) = selection.get(&self.entries[index].name) {
                    self.selected.insert(i);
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

    pub fn sort(&mut self, hidden: bool) {
        let column = self.column;
        self.entries.sort_by_cached_key(|e| {
            let folders_first = e.kind != Kind::Folder;
            let name = e.name.to_lowercase();
            (
                folders_first,
                if column == Column::Size { e.size } else { 0 },
                if column == Column::Modified {
                    e.modified
                } else {
                    None
                },
                name,
            )
        });
        if self.descending {
            let first_file = self.entries.partition_point(|e| e.kind == Kind::Folder);
            self.entries[..first_file].reverse();
            self.entries[first_file..].reverse();
        }
        self.filter(hidden);
    }

    pub fn filter(&mut self, hidden: bool) {
        let q = self.search.to_lowercase();
        self.visible = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                (hidden || !e.hidden) && (q.is_empty() || e.name.to_lowercase().contains(&q))
            })
            .map(|(i, _)| i)
            .collect();
        self.clear_selection();
    }

    pub fn clear_selection(&mut self) {
        self.selected.clear();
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
            self.selected = (a.min(row)..=a.max(row)).collect();
        } else {
            self.anchor = Some(row);
            if !toggle {
                self.selected.clear();
            }
            if !self.selected.insert(row) {
                self.selected.remove(&row);
            }
        }
    }

    pub fn at(&self, row: usize) -> &Entry {
        &self.entries[self.visible[row]]
    }

    pub fn selection(&self) -> impl Iterator<Item = &Entry> {
        self.selected.iter().map(|&i| self.at(i))
    }
}

#[cfg(test)]
mod tests;
