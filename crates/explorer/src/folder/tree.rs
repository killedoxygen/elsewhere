//! Folders opened in place under their parent, and the listings that takes.
use crate::{Entry, Location};
use std::{collections::HashSet, sync::Arc};

/// The listing of a folder other than the one in front: one opened in the tree, a parent
/// shown as a column, or the folder a column peeks into.
pub enum Branch {
    Reading,
    Ready(super::order::BranchListing),
    Failed(String),
}

#[derive(Default)]
pub(super) struct Tree {
    pub open: HashSet<Location>,
    pub rows: Vec<Twig>,
    /// File bytes before each row, and after the last.
    pub bytes: Vec<u128>,
    /// The branches that are drawn, each with where it is.
    pub lists: Vec<(Location, Arc<Vec<Entry>>)>,
    /// The row each top-level entry landed on.
    pub roots: Vec<u32>,
}

#[derive(Clone, Copy)]
pub(super) struct Twig {
    pub depth: u16,
    /// The row of the folder this one is inside, when it is not at the top.
    pub parent: Option<u32>,
    pub spot: Spot,
}

#[derive(Clone, Copy)]
pub(super) enum Spot {
    /// A row of the folder itself, by its display position.
    Root(u32),
    Branch {
        list: u32,
        index: u32,
    },
}
