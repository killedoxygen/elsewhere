//! Widths are kept per tab in points. The name takes the space left over.
use super::{Details, Key};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Kind,
    Size,
    Modified,
    Permissions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Widths([u16; 4]);

impl Default for Widths {
    fn default() -> Self {
        Self([104, 64, 108, 92])
    }
}

impl Widths {
    pub fn get(self, edge: Edge) -> f32 {
        self.0[edge as usize] as f32
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Resize {
    pub key: Key,
    edge: Edge,
    start: f32,
    width: f32,
    limit: f32,
}

impl Resize {
    pub(super) fn start(key: Key, edge: Edge, x: f32, details: Details, available: f32) -> Self {
        let width = details.widths.get(edge);
        let limit = (width + available - details.occupied() - 186.).clamp(width, 320.);
        Self {
            key,
            edge,
            start: x,
            width,
            limit,
        }
    }
    pub fn update(self, widths: &mut Widths, x: f32) {
        let min = match self.edge {
            Edge::Kind => 70.,
            Edge::Size => 56.,
            Edge::Modified => 98.,
            Edge::Permissions => 88.,
        };
        widths.0[self.edge as usize] =
            (self.width + self.start - x).clamp(min, self.limit).round() as u16;
    }
}

impl Details {
    pub(super) fn edges(self) -> impl Iterator<Item = Edge> {
        [
            self.kind.then_some(Edge::Kind),
            self.size.then_some(Edge::Size),
            self.modified.then_some(Edge::Modified),
            self.permissions.then_some(Edge::Permissions),
        ]
        .into_iter()
        .flatten()
    }

    fn occupied(self) -> f32 {
        self.edges().map(|edge| self.widths.get(edge) + 8.).sum()
    }

    pub(super) fn fitting(mut self, width: f32) -> Self {
        if width < 440. {
            self.modified = false
        }
        if width < 544. {
            self.kind = false
        }
        if width < 628. || self.occupied() + 186. > width {
            self.permissions = false
        }
        if self.occupied() + 186. > width {
            self.kind = false
        }
        if self.occupied() + 186. > width {
            self.modified = false
        }
        // On a temporarily narrowed pane the preference remains intact.
        if self.occupied() + 186. > width {
            self.widths.0[Edge::Size as usize] = (width - 194.).max(56.) as u16;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_preserves_name_and_reflow_preserves_preference() {
        let mut d = Details::default();
        let drag = Resize::start(1, Edge::Size, 420., d, 600.);
        drag.update(&mut d.widths, 350.);
        assert_eq!(d.widths.get(Edge::Size), 134.);
        drag.update(&mut d.widths, 0.);
        assert!(d.occupied() + 186. <= 600.);
        assert!(d.fitting(320.).occupied() + 186. <= 320.);
        assert_eq!(d.fitting(600.), d);
        drag.update(&mut d.widths, 600.);
        assert_eq!(d.widths.get(Edge::Size), 56.);
    }
}
