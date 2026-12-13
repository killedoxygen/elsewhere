//! A contiguous selection needs two endpoints, even in a million-row folder.
//! Only individual toggles allocate. Iteration always follows display order.
use std::{collections::BTreeSet, ops::Range};

#[derive(Default)]
pub struct Selection {
    span: Range<usize>,
    toggles: BTreeSet<usize>,
    count: usize,
    bytes: u128,
}

impl Selection {
    pub fn contains(&self, row: &usize) -> bool {
        self.span.contains(row) ^ self.toggles.contains(row)
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub(super) fn bytes(&self) -> u64 {
        self.bytes.try_into().unwrap_or(u64::MAX)
    }

    pub(super) fn range(span: Range<usize>, bytes: u128) -> Self {
        Self {
            count: span.len(),
            span,
            bytes,
            ..Default::default()
        }
    }

    pub(super) fn toggle(&mut self, row: usize, bytes: u128) {
        if self.contains(&row) {
            self.count -= 1;
            self.bytes -= bytes;
        } else {
            self.count += 1;
            self.bytes += bytes;
        }
        if !self.toggles.insert(row) {
            self.toggles.remove(&row);
        }
    }

    /// The selected rows, in display order.
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.toggles
            .range(..self.span.start)
            .copied()
            .chain(self.span.clone().filter(|i| !self.toggles.contains(i)))
            .chain(self.toggles.range(self.span.end..).copied())
    }
}
