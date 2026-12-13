//! Build the expensive part of a listing away from the window thread.
//! The listing contains no selection, cursor, or navigation state.
use super::{Column, Entry, Index, Location, Matches, Nav, Pane};
use std::sync::Arc;

pub struct Listing {
    pub(super) entries: Arc<Vec<Entry>>,
    pub(super) index: Index,
    pub(super) visible: Matches,
}

pub struct Prepare {
    previous: Option<(Location, Arc<Vec<Entry>>)>,
    column: Column,
    hidden: bool,
    query: String,
}

impl Pane {
    pub fn prepare(&self, nav: Nav) -> Prepare {
        let refresh = matches!(nav, Nav::Refresh);
        Prepare {
            previous: refresh.then(|| (self.path.clone(), self.entries.clone())),
            column: self.column,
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
    pub fn connection(hidden: bool) -> Self {
        Self {
            previous: None,
            column: Column::Name,
            hidden,
            query: String::new(),
        }
    }

    pub async fn run(
        self,
        path: Location,
        entries: Vec<Entry>,
    ) -> anyhow::Result<(Location, Option<Box<Listing>>)> {
        let small = entries.len() < 1024;
        let build = move || {
            let listing = self.build(&path, entries);
            (path, listing)
        };
        Ok(if small {
            build()
        } else {
            tokio::task::spawn_blocking(build).await?
        })
    }

    pub(super) fn build(self, path: &Location, entries: Vec<Entry>) -> Option<Box<Listing>> {
        if let Some((old, files)) = self.previous
            && old == *path
            && *files == entries
        {
            return None;
        }
        let mut index = Index::new(&entries);
        index.sort(&entries, self.column);
        let mut visible = Matches::default();
        index.filter(&entries, &mut visible, &self.query, self.hidden);
        Some(Box::new(Listing {
            entries: Arc::new(entries),
            index,
            visible,
        }))
    }
}
