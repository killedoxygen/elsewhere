//! Sort indices instead of moving file records. Fold each filename once per listing.
use super::{Column, Entry};

const CACHE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Index {
    order: Vec<usize>,
    folded: Vec<String>,
    /// The column and folders-first choice the order was last built for.
    sorted: Option<(Column, bool)>,
    query: Option<String>,
    cache: Vec<(String, Matches)>,
    hidden: usize,
    show_hidden: bool,
    pub total: usize,
}

impl Index {
    pub fn new(entries: &[Entry]) -> Self {
        Self {
            order: (0..entries.len()).collect(),
            folded: entries.iter().map(|e| e.name.to_lowercase()).collect(),
            hidden: entries.iter().filter(|e| e.hidden).count(),
            ..Default::default()
        }
    }

    pub fn entry<'a>(&self, entries: &'a [Entry], pos: usize) -> &'a Entry {
        &entries[self.order[pos]]
    }

    pub fn sort(&mut self, entries: &[Entry], column: Column, folders_first: bool) {
        if self.sorted == Some((column, folders_first)) {
            return;
        }
        // Extensions are only worked out when the order asks for them.
        let extensions: Vec<String> = if column == Column::Kind {
            entries.iter().map(Entry::extension).collect()
        } else {
            Vec::new()
        };
        self.order.sort_unstable_by_key(|&i| {
            super::order::key(
                &entries[i],
                column,
                folders_first,
                &self.folded[i],
                extensions.get(i),
            )
        });
        self.sorted = Some((column, folders_first));
        self.query = None;
        self.cache.clear();
    }

    fn folders_first(&self) -> bool {
        self.sorted.is_none_or(|(_, first)| first)
    }

    pub fn current(&self, search: &str, hidden: bool) -> bool {
        self.show_hidden == hidden
            && self
                .query
                .as_ref()
                .is_some_and(|q| *q == search.to_lowercase())
    }

    pub fn filter(
        &mut self,
        entries: &[Entry],
        visible: &mut Matches,
        search: &str,
        show_hidden: bool,
    ) {
        let query = search.to_lowercase();
        if self.show_hidden != show_hidden {
            self.cache.clear();
            self.query = None;
        }
        self.total = entries.len() - if show_hidden { 0 } else { self.hidden };
        self.show_hidden = show_hidden;
        let previous = self.query.replace(query);
        let query = self.query.as_deref().unwrap();
        if previous.as_deref() == Some(query) {
            return;
        }
        // Keep a small history in both directions. Repeated edits, clearing
        // and backspacing can all restore positions and byte totals at once.
        if let Some(i) = self.cache.iter().position(|(key, _)| key == query) {
            let (_, rows) = self.cache.remove(i);
            let old = std::mem::replace(visible, rows);
            self.remember(previous, old);
            return;
        }
        let matches = |pos: usize| {
            let i = self.order[pos];
            (show_hidden || !entries[i].hidden)
                && (query.is_empty() || self.folded[i].contains(query))
        };
        let narrower = previous.as_deref().is_some_and(|p| query.starts_with(p));
        // Keep small results for backspacing. Reuse larger allocations in place.
        let cache = previous.is_some() && visible.storage() <= CACHE_BYTES;
        let old = cache.then(|| std::mem::take(visible));
        match &old {
            Some(rows) if narrower => visible
                .positions
                .extend(rows.iter().copied().filter(|&p| matches(p))),
            None if narrower => visible.positions.retain(|&p| matches(p)),
            _ => {
                visible.positions.clear();
                visible
                    .positions
                    .extend((0..entries.len()).filter(|&p| matches(p)));
            }
        }
        if let Some(rows) = old {
            self.remember(previous, rows);
        }
        visible.measure(self, entries);
    }

    fn remember(&mut self, previous: Option<String>, rows: Matches) {
        let Some(key) = previous else { return };
        if key.len() > 1024 || rows.storage() > CACHE_BYTES {
            return;
        }
        self.cache.push((key, rows));
        let mut bytes: usize = self.cache.iter().map(|(_, rows)| rows.storage()).sum();
        while self.cache.len() > 8 || bytes > CACHE_BYTES {
            bytes -= self.cache.remove(0).1.storage();
        }
    }
}

/// Positions in the ascending sort order and their file-byte prefix sums.
#[derive(Default)]
pub struct Matches {
    positions: Vec<usize>,
    pub(super) bytes: Vec<u128>,
    pub(super) folders: usize,
}

impl std::ops::Deref for Matches {
    type Target = [usize];
    fn deref(&self) -> &[usize] {
        &self.positions
    }
}

impl Matches {
    fn storage(&self) -> usize {
        self.positions.capacity() * size_of::<usize>() + self.bytes.capacity() * size_of::<u128>()
    }

    fn measure(&mut self, index: &Index, entries: &[Entry]) {
        let entry = |pos| index.entry(entries, pos);
        self.folders = super::partition(&self.positions, index.folders_first(), entry);
        super::measure(&mut self.bytes, self.positions.iter().copied().map(entry));
    }
}
