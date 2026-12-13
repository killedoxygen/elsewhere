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
    Root(usize),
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
    parent: Vec<usize>,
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
        self.parent.resize(plan.rows.len(), 0);
        self.groups.resize(plan.roots.len(), Default::default());
        for (root, group) in plan.roots.iter().enumerate() {
            for &i in &group.changes {
                self.parent[i] = root;
                self.account(plan, i, true);
            }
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
        let group = &mut self.groups[self.parent[i]];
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
        if let Some(root) = line.group(plan) {
            return self.groups[root][side as usize];
        }
        let Some(index) = line.direct(plan) else {
            return Coverage::default();
        };
        let row = &plan.rows[index];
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
        self.cursor = self.lines.iter().position(|&line| line == Line::Root(root));
    }

    fn layout(&mut self, plan: &Plan) {
        self.lines.clear();
        for (i, root) in plan.roots.iter().enumerate() {
            self.lines.push(Line::Root(i));
            if self.expanded.contains(&i) {
                self.lines
                    .extend(root.changes.iter().copied().map(Line::Child));
            }
        }
    }
}

impl Line {
    pub fn group(self, plan: &Plan) -> Option<usize> {
        match self {
            Self::Root(i) if plan.roots[i].nested(plan) => Some(i),
            _ => None,
        }
    }

    pub fn direct(self, plan: &Plan) -> Option<usize> {
        match self {
            Self::Child(i) => Some(i),
            Self::Root(i) if !plan.roots[i].nested(plan) => plan.roots[i].changes.first().copied(),
            _ => None,
        }
    }

    pub fn choices(self, plan: &Plan, side: Side) -> Vec<usize> {
        if let Some(group) = self.group(plan) {
            return plan.roots[group]
                .changes
                .iter()
                .copied()
                .filter(|&i| {
                    let row = &plan.rows[i];
                    row.offered(side)
                })
                .collect();
        }
        self.direct(plan)
            .filter(|&i| plan.rows[i].can_send(side))
            .into_iter()
            .collect()
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
