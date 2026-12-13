//! An open selection is a two-sided preview. Show the version already at
//! the destination even if it is outside the viewport or a filter hides it.
use super::*;
use crate::files::Entry;
use std::sync::{Arc, Weak};

/// Only the listing and the exact selected name affect the lookup. Scrolling,
/// progress frames and moving the splitter must never scan the directory.
#[derive(Default)]
pub(in crate::ui) struct Destination {
    listing: Weak<Vec<Entry>>,
    name: String,
    index: Option<usize>,
}

impl Destination {
    fn lookup<'a>(&mut self, entries: &'a Arc<Vec<Entry>>, name: &str) -> Option<&'a Entry> {
        if self.name != name || self.listing.as_ptr() != Arc::as_ptr(entries) {
            self.listing = Arc::downgrade(entries);
            self.name = name.to_owned();
            self.index = entries.iter().position(|e| e.name == name);
        }
        self.index.map(|i| &entries[i])
    }
}

impl Desktop {
    pub(in crate::ui::views) fn view_both(&mut self) {
        let source = self.app.active;
        let Some(a) = self
            .app
            .pane(source)
            .selection()
            .next()
            .filter(|e| e.kind == Kind::File)
        else {
            return;
        };
        let Some(b) = self
            .destination
            .lookup(&self.app.pane(source.opposite()).entries, &a.name)
            .filter(|e| e.kind == Kind::File)
        else {
            return self
                .app
                .notice("No file with this name in the other folder.");
        };
        let mut files = [a.clone(), b.clone()];
        if source == Side::Remote {
            files.swap(0, 1)
        }
        self.app.preview_versions(files);
    }
}

#[cfg(test)]
mod tests {
    use super::{Arc, Destination, Entry, Kind};
    #[test]
    fn refresh_and_selection_both_invalidate_the_destination() {
        let make = |size| {
            Arc::new(vec![Entry {
                name: "Film".into(),
                kind: Kind::File,
                size,
                modified: None,
                hidden: false,
                target: None,
            }])
        };
        let mut hint = Destination::default();
        let first = make(9);
        assert!(hint.lookup(&first, "film").is_none());
        assert_eq!(hint.lookup(&first, "Film").unwrap().size, 9);
        assert_eq!(hint.lookup(&make(13), "Film").unwrap().size, 13);
    }
}
