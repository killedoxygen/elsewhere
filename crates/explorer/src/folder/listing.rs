//! Build the expensive part of a listing away from the window thread.
//! The listing contains no selection, cursor, or navigation state.
use super::{Column, Entry, Folder, Index, Location, Matches, Nav};
use std::sync::Arc;

pub struct Listing {
    pub(super) entries: Arc<Vec<Entry>>,
    pub(super) index: Index,
    pub(super) visible: Matches,
}

pub struct Prepare {
    previous: Option<(Location, Arc<Vec<Entry>>)>,
    column: Column,
    folders_first: bool,
    hidden: bool,
    query: String,
}

impl Folder {
    pub fn prepare(&self, nav: Nav) -> Prepare {
        let refresh = matches!(nav, Nav::Refresh);
        Prepare {
            previous: refresh.then(|| (self.path.clone(), self.entries.clone())),
            column: self.column,
            folders_first: self.folders_first,
            hidden: self.show_hidden,
            query: if refresh {
                self.search.clone()
            } else {
                String::new()
            },
        }
    }
}

impl Prepare {
    /// For a folder nothing is known about yet.
    pub fn fresh(hidden: bool) -> Self {
        Self {
            previous: None,
            column: Column::Name,
            folders_first: true,
            hidden,
            query: String::new(),
        }
    }

    /// Sort and filter the entries. `None` means the folder already shows exactly this.
    /// Thousands of entries take a while: call it away from the window thread.
    pub fn build(self, path: &Location, entries: Vec<Entry>) -> Option<Box<Listing>> {
        if let Some((old, files)) = self.previous
            && old == *path
            && *files == entries
        {
            return None;
        }
        let mut index = Index::new(&entries);
        index.sort(&entries, self.column, self.folders_first);
        let mut visible = Matches::default();
        index.filter(&entries, &mut visible, &self.query, self.hidden);
        Some(Box::new(Listing {
            entries: Arc::new(entries),
            index,
            visible,
        }))
    }
}
