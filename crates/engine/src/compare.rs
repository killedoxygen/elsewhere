//! Build a read-only comparison. Only checked rows can become transfer jobs.
use explorer::{Entry, Kind};
#[cfg(test)]
mod tests;
use crate::Side;
use crate::transfer::{Fingerprint, Guard, Node, Policy, Pool, Transfer};
mod scan;
pub use scan::{Visibility, scan, scan_filtered};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difference {
    /// Only on the left.
    Left,
    /// Only on the right.
    Right,
    Modified,
    Unsupported,
}

pub struct Change {
    pub relative: String,
    pub difference: Difference,
    /// Index into the current plan's roots, rebuilt after a partial send.
    pub root: usize,
    entries: [Option<Entry>; 2],
    paths: [Node; 2],
    hashes: Option<[Fingerprint; 2]>,
    /// A single origin makes sending the same path both ways impossible.
    pub source: Option<Side>,
}

impl Change {
    pub fn can_send(&self, source: Side) -> bool {
        matches!(
            (self.difference, source),
            (Difference::Modified, _)
                | (Difference::Left, Side::Left)
                | (Difference::Right, Side::Right)
        )
    }
    /// A bulk action must never reverse the direction of an individual file.
    pub fn offered(&self, source: Side) -> bool {
        self.can_send(source) && self.source.is_none_or(|s| s == source)
    }

    pub fn newer(&self) -> Option<Side> {
        let a = self.entry(Side::Left)?.modified?;
        let b = self.entry(Side::Right)?.modified?;
        (a != b).then_some(if a > b { Side::Left } else { Side::Right })
    }
    pub fn entry(&self, side: Side) -> Option<&Entry> {
        self.entries[side as usize].as_ref()
    }

    fn transfer(&self, source: Side) -> Option<Transfer> {
        let meta = self.entry(source)?;
        let from = source as usize;
        let to = source.opposite() as usize;
        let mut task = Transfer::new(self.paths[from].clone(), self.paths[to].clone(), meta.kind);
        if let Some(hashes) = self.hashes {
            task.policy = Policy::Replace;
            task.guard = Some(Guard {
                source: Some(hashes[from]),
                destination: Some(hashes[to]),
                ..Default::default()
            });
        } else if meta.kind == Kind::File {
            task.guard = Some(Guard {
                source_info: Some((meta.size, meta.modified)),
                ..Default::default()
            });
        }
        Some(task)
    }
}

/// Top-level entries from the scan, including matches. Their children refer to
/// the exact files we compared, even if a pane refreshes during review.
pub struct Root {
    entries: [Option<Entry>; 2],
    pub changes: Vec<usize>,
}
impl Root {
    pub fn entry(&self, side: Side) -> Option<&Entry> {
        self.entries[side as usize].as_ref()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    From(Side),
    Both,
}

impl Scope {
    pub fn contains(self, source: Side) -> bool {
        self == Self::Both || self == Self::From(source)
    }
}

pub struct Plan {
    pub left: Node,
    pub right: Node,
    pub rows: Vec<Change>,
    pub roots: Vec<Root>,
    /// Count unchanged entries at the same level as the pane captions.
    pub matching_roots: usize,
}

impl Plan {
    fn index(&mut self) {
        let mut roots = std::collections::HashMap::with_capacity(self.roots.len());
        for (i, root) in self.roots.iter_mut().enumerate() {
            root.changes.clear();
            let entry = root.entries.iter().flatten().next().unwrap();
            roots.insert(entry.name.as_str(), (i, &mut root.changes));
        }
        for (i, change) in self.rows.iter_mut().enumerate() {
            let name = change.relative.split('/').next().unwrap();
            let (root, changes) = roots.get_mut(name).expect("a scanned path has a root");
            change.root = *root;
            changes.push(i);
        }
        self.matching_roots = self
            .roots
            .iter()
            .filter(|root| root.changes.is_empty())
            .count();
    }

    pub fn tick(&mut self, rows: &[usize], source: Side, on: bool) {
        for &index in rows {
            if let Some(row) = self.rows.get_mut(index)
                && row.can_send(source)
                && (on || row.source == Some(source))
            {
                row.source = on.then_some(source);
            }
        }
    }

    pub fn selected(&self, scope: Scope) -> impl Iterator<Item = (&Change, Side)> {
        self.rows.iter().filter_map(move |row| {
            let side = row.source?;
            scope.contains(side).then_some((row, side))
        })
    }

    pub fn jobs(&self, scope: Scope) -> Vec<Transfer> {
        self.selected(scope)
            .filter_map(|(row, source)| {
                let mut task = row.transfer(source)?;
                task.root = Some(if source == Side::Left {
                    self.right.clone()
                } else {
                    self.left.clone()
                });
                Some(task)
            })
            .collect()
    }

    pub fn sent(&mut self, scope: Scope) {
        let keep = |row: &Change| !row.source.is_some_and(|s| scope.contains(s));
        self.roots.retain(|root| {
            root.changes.is_empty() || root.changes.iter().any(|&i| keep(&self.rows[i]))
        });
        self.rows.retain(keep);
        self.index();
    }
}
