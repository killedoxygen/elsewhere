//! The lines of a comparison as both sides show them. Rebuilt on changes, never while
//! scrolling.
use crate::model::Rows;
use engine::{
    Side,
    compare::{Difference, Plan},
};
use explorer::Kind;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Line {
    /// Unchanged entries and expandable groups index the scan's roots.
    Same(usize),
    Group(usize),
    /// Both kinds of selectable lines index the exact change.
    Direct(usize),
    Child(usize),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub count: usize,
    bytes: u128,
    pub replacements: Rows,
    pub offered: Rows,
}

impl Totals {
    pub fn bytes(&self) -> u64 {
        self.bytes.try_into().unwrap_or(u64::MAX)
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Coverage {
    pub selected: usize,
    pub total: usize,
}

#[derive(Default)]
pub struct Table {
    pub lines: Vec<Line>,
    pub expanded: BTreeSet<usize>,
    pub cursor: Option<usize>,
    sides: [Totals; 2],
    groups: Vec<[Coverage; 2]>,
}

fn total_after(count: usize, add: bool) -> usize {
    if add { count + 1 } else { count - 1 }
}

impl Table {
    pub fn totals(&self, side: Side) -> &Totals {
        &self.sides[side as usize]
    }

    pub fn load(&mut self, plan: &Plan) {
        *self = Self::default();
        self.layout(plan);
        self.groups.resize(plan.roots.len(), Default::default());
        for i in 0..plan.rows.len() {
            self.account(plan, i, true);
        }
    }

    /// Update the two directions and the containing folder, even when a
    /// modified file switches direction. Unrelated rows never need a recount.
    pub fn tick(&mut self, plan: &mut Plan, rows: &[usize], source: Side, on: bool) {
        for &i in rows {
            let Some(row) = plan.rows.get(i) else {
                continue;
            };
            if !row.can_send(source) || (row.source == Some(source)) == on {
                continue;
            }
            self.account(plan, i, false);
            plan.tick(&[i], source, on);
            self.account(plan, i, true);
        }
    }

    fn account(&mut self, plan: &Plan, i: usize, add: bool) {
        let row = &plan.rows[i];
        let group = &mut self.groups[row.root];
        for side in [Side::Left, Side::Right] {
            let total = &mut self.sides[side as usize];
            let coverage = &mut group[side as usize];
            if row.offered(side) {
                total.offered.set(i, add);
                coverage.total = total_after(coverage.total, add);
            }
            if row.source == Some(side) {
                total.count = total_after(total.count, add);
                coverage.selected = total_after(coverage.selected, add);
                if row.difference == Difference::Modified {
                    total.replacements.set(i, add);
                }
                if let Some(entry) = row.entry(side)
                    && entry.kind == Kind::File
                {
                    let bytes = u128::from(entry.size);
                    if add {
                        total.bytes += bytes;
                    } else {
                        total.bytes -= bytes;
                    }
                }
            }
        }
    }

    /// Reading the state of a closed folder takes constant time, even while
    /// a transfer animates above a folder with thousands of children.
    pub fn coverage(&self, plan: &Plan, line: Line, side: Side) -> Coverage {
        let row = match line {
            Line::Same(_) => return Coverage::default(),
            Line::Group(root) => return self.groups[root][side as usize],
            Line::Child(i) | Line::Direct(i) => &plan.rows[i],
        };
        Coverage {
            selected: usize::from(row.source == Some(side)),
            total: usize::from(row.can_send(side)),
        }
    }

    pub fn expand(&mut self, plan: &Plan, root: usize) {
        if !self.expanded.remove(&root) {
            self.expanded.insert(root);
        }
        self.layout(plan);
        self.cursor = self
            .lines
            .iter()
            .position(|&line| line == Line::Group(root));
    }

    fn layout(&mut self, plan: &Plan) {
        self.lines.clear();
        for (i, root) in plan.roots.iter().enumerate() {
            let line = match root.changes.first() {
                None => Line::Same(i),
                Some(&row) if !plan.rows[row].relative.contains('/') => Line::Direct(row),
                Some(_) => Line::Group(i),
            };
            self.lines.push(line);
            if self.expanded.contains(&i) {
                self.lines
                    .extend(root.changes.iter().copied().map(Line::Child));
            }
        }
    }
}

impl Line {
    pub fn choices(self, plan: &Plan, side: Side) -> Vec<usize> {
        match self {
            Self::Group(group) => plan.roots[group]
                .changes
                .iter()
                .copied()
                .filter(|&i| plan.rows[i].offered(side))
                .collect(),
            Self::Direct(i) | Self::Child(i) if plan.rows[i].can_send(side) => vec![i],
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
