//! A pane owns a stack of tabs. A split owns geometry, never file or session state.
//! IDs stay stable as neighbours close, move, or split.
use serde::{Deserialize, Serialize};

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PaneId(pub usize);

impl PaneId {
    pub const FIRST: Self = Self(0);
    pub const SECOND: Self = Self(1);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    Columns,
    Rows,
}

/// A physical edge, independent of which pane last had focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl From<Axis> for Direction {
    fn from(axis: Axis) -> Self {
        match axis {
            Axis::Columns => Self::Right,
            Axis::Rows => Self::Down,
        }
    }
}

impl Direction {
    fn axis(self) -> Axis {
        match self {
            Self::Left | Self::Right => Axis::Columns,
            Self::Up | Self::Down => Axis::Rows,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Tile {
    Pane(PaneId),
    Split {
        axis: Axis,
        fraction: f32,
        children: Box<[Tile; 2]>,
    },
}

impl Tile {
    pub fn split(&mut self, pane: PaneId, new: PaneId, direction: Direction) -> bool {
        match self {
            Self::Pane(id) if *id == pane => {
                let mut children = [Self::Pane(pane), Self::Pane(new)];
                if matches!(direction, Direction::Left | Direction::Up) {
                    children.swap(0, 1);
                }
                *self = Self::Split {
                    axis: direction.axis(),
                    fraction: 0.5,
                    children: Box::new(children),
                };
                true
            }
            Self::Pane(_) => false,
            Self::Split { children, .. } => {
                children.iter_mut().any(|c| c.split(pane, new, direction))
            }
        }
    }

    pub fn panes(&self) -> Vec<PaneId> {
        fn visit(node: &Tile, out: &mut Vec<PaneId>) {
            match node {
                Tile::Pane(id) => out.push(*id),
                Tile::Split { children, .. } => {
                    visit(&children[0], out);
                    visit(&children[1], out);
                }
            }
        }
        let mut out = Vec::new();
        visit(self, &mut out);
        out
    }

    /// The split next to a pane, or the boundary identified by the first
    /// pane on the far side. Each such boundary has a unique successor.
    pub fn boundary(&mut self, successor: PaneId) -> Option<&mut Self> {
        if let Self::Split { children, .. } = self
            && children[1].first() == successor
        {
            return Some(self);
        }
        let Self::Split { children, .. } = self else {
            return None;
        };
        children.iter_mut().find_map(|c| c.boundary(successor))
    }

    pub fn first(&self) -> PaneId {
        match self {
            Self::Pane(id) => *id,
            Self::Split { children, .. } => children[0].first(),
        }
    }

    pub fn rotate(&mut self, pane: PaneId) -> bool {
        let Self::Split { axis, children, .. } = self else {
            return false;
        };
        if children.contains(&Self::Pane(pane)) {
            *axis = match axis {
                Axis::Columns => Axis::Rows,
                Axis::Rows => Axis::Columns,
            };
            true
        } else {
            children.iter_mut().any(|c| c.rotate(pane))
        }
    }

    pub fn balance(&mut self) {
        if let Self::Split {
            fraction, children, ..
        } = self
        {
            *fraction = 0.5;
            for child in children.iter_mut() {
                child.balance();
            }
        }
    }

    pub fn remove(&mut self, pane: PaneId) -> Option<PaneId> {
        let Self::Split { children, .. } = self else {
            return None;
        };
        if let Some(at) = children.iter().position(|c| *c == Self::Pane(pane)) {
            *self = std::mem::replace(&mut children[1 - at], Self::Pane(pane));
            Some(self.first())
        } else {
            children.iter_mut().find_map(|c| c.remove(pane))
        }
    }

    pub fn swap(&mut self, a: PaneId, b: PaneId) {
        match self {
            Self::Pane(id) if *id == a => *id = b,
            Self::Pane(id) if *id == b => *id = a,
            Self::Pane(_) => (),
            Self::Split { children, .. } => {
                for child in children.iter_mut() {
                    child.swap(a, b)
                }
            }
        }
    }
}
