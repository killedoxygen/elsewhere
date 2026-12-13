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
    pub left: Option<Entry>,
    pub right: Option<Entry>,
    left_path: Node,
    right_path: Node,
    hashes: Option<(Fingerprint, Fingerprint)>,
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
        let a = self.left.as_ref()?.modified?;
        let b = self.right.as_ref()?.modified?;
        (a != b).then_some(if a > b { Side::Left } else { Side::Right })
    }
    pub fn entry(&self, side: Side) -> Option<&Entry> {
        match side {
            Side::Left => self.left.as_ref(),
            Side::Right => self.right.as_ref(),
        }
    }

    fn transfer(&self, source: Side) -> Option<Transfer> {
        let rightward = source == Side::Left;
        let (from, to) = if rightward {
            (&self.left_path, &self.right_path)
        } else {
            (&self.right_path, &self.left_path)
        };
        let meta = self.entry(source)?;
        let mut task = Transfer::new(from.clone(), to.clone(), meta.kind);
        if let Some((a, b)) = self.hashes {
            task.policy = Policy::Replace;
            let (src, dst) = if rightward { (a, b) } else { (b, a) };
            task.guard = Some(Guard {
                source: Some(src),
                destination: Some(dst),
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
    pub left: Option<Entry>,
    pub right: Option<Entry>,
    pub changes: Vec<usize>,
}
impl Root {
    pub fn entry(&self, side: Side) -> Option<&Entry> {
        match side {
            Side::Left => self.left.as_ref(),
            Side::Right => self.right.as_ref(),
        }
    }
    pub fn nested(&self, plan: &Plan) -> bool {
        self.changes
            .first()
            .is_some_and(|&i| plan.rows[i].relative.contains('/'))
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
        let mut roots: std::collections::HashMap<_, _> = self
            .roots
            .iter_mut()
            .map(|root| {
                root.changes.clear();
                let entry = root.left.as_ref().or(root.right.as_ref()).unwrap();
                (entry.name.as_str(), &mut root.changes)
            })
            .collect();
        for (i, change) in self.rows.iter().enumerate() {
            let name = change.relative.split('/').next().unwrap();
            roots
                .get_mut(name)
                .expect("a scanned path has a root")
                .push(i);
        }
        self.matching_roots = roots.values().filter(|entries| entries.is_empty()).count();
    }

    pub fn tick(&mut self, rows: &[usize], source: Side, on: bool) {
        for &index in rows {
            if let Some(row) = self.rows.get_mut(index)
                && row.can_send(source)
            {
                if on {
                    row.source = Some(source);
                } else if row.source == Some(source) {
                    row.source = None;
                }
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
        self.roots.retain(|root| {
            root.changes.is_empty()
                || root
                    .changes
                    .iter()
                    .any(|&i| !self.rows[i].source.is_some_and(|s| scope.contains(s)))
        });
        self.rows
            .retain(|row| !row.source.is_some_and(|s| scope.contains(s)));
        self.index();
    }
}
