//! Navigation works against the real panes before the preview moved them.
//! Every input resolves to one existing pane and one of its four edges.
use super::{Direction, PaneId, Rect};
use Direction::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Target {
    pub pane: PaneId,
    pub edge: Direction,
}

fn contains(r: Rect, x: f32, y: f32) -> bool {
    x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height
}

impl Target {
    /// Step through the current edge to a real neighbour. At the window
    /// boundary just turn the split. When two neighbours share an edge,
    /// the turn chooses which end to enter.
    pub fn turn(self, edge: Direction, panes: &[(PaneId, Rect)]) -> Self {
        let here = Self {
            pane: self.pane,
            edge,
        };
        let Some((_, r)) = panes.iter().find(|(id, _)| *id == self.pane) else {
            return here;
        };
        let mut x = r.x
            + match edge {
                Left => 0.5,
                Right => r.width - 0.5,
                _ => r.width * 0.5,
            };
        let mut y = r.y
            + match edge {
                Up => 0.5,
                Down => r.height - 0.5,
                _ => r.height * 0.5,
            };
        match (self.edge, edge) {
            (Left, Right) | (Right, Left) | (Up, Down) | (Down, Up) => return here,
            (Left, _) => x = r.x - 0.5,
            (Right, _) => x = r.x + r.width + 0.5,
            (Up, _) => y = r.y - 0.5,
            (Down, _) => y = r.y + r.height + 0.5,
        }
        panes
            .iter()
            .find(|(_, r)| contains(*r, x, y))
            .map_or(here, |&(pane, _)| Self { pane, edge })
    }

    /// The closest edge wins, including in corners. Leave the centre
    /// clear so the user can drop there to cancel.
    pub fn at(panes: &[(PaneId, Rect)], x: f32, y: f32) -> Option<Self> {
        let &(pane, r) = panes.iter().find(|(_, r)| contains(*r, x, y))?;
        let x = x - r.x;
        let y = y - r.y;
        let (distance, edge) = [
            (x, Left),
            (r.width - x, Right),
            (y, Up),
            (r.height - y, Down),
        ]
        .into_iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
        let extent = match edge {
            Left | Right => r.width,
            Up | Down => r.height,
        };
        (distance <= extent / 3.).then_some(Self { pane, edge })
    }
}
