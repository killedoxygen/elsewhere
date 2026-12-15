//! Measure the whole split tree before placing anything. When space runs
//! out, only the presentation changes. The tree and ratios are untouched.
use super::{Axis, PaneId, Tile, metric};

const MIN_HEIGHT: f32 = 190.;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy)]
pub(super) struct Divider {
    pub pane: PaneId,
    pub axis: Axis,
    pub area: Rect,
    pub offset: f32,
}

impl Divider {
    pub fn fraction(self, x: f32, y: f32) -> f32 {
        match self.axis {
            Axis::Columns => (x - self.area.x) / self.area.width,
            Axis::Rows => (y - self.area.y) / self.area.height,
        }
        .clamp(0., 1.)
    }
}

#[derive(Default)]
pub(super) struct Layout {
    pub width: f32,
    pub height: f32,
    pub shelf: f32,
    pub compact: bool,
    pub panes: Vec<(PaneId, Rect)>,
    pub dividers: Vec<Divider>,
}

fn minimum(tree: &Tile) -> (f32, f32) {
    let Tile::Split { axis, children, .. } = tree else {
        return (metric::PANE_MIN, MIN_HEIGHT);
    };
    let (a, b) = minimum(&children[0]);
    let (c, d) = minimum(&children[1]);
    match axis {
        Axis::Columns => ((a + c).max(metric::COMPACT_BELOW), b.max(d)),
        Axis::Rows => (a.max(c), b + d),
    }
}

impl Layout {
    pub fn new(
        width: f32,
        height: f32,
        shelf: f32,
        tree: &Tile,
        active: PaneId,
        zoom: bool,
    ) -> Self {
        let (w, h) = minimum(tree);
        let compact =
            matches!(tree, Tile::Split { .. }) && (zoom || width - shelf < w || height < h);
        let mut layout = Self {
            width,
            height,
            shelf,
            compact,
            ..Default::default()
        };
        let area = Rect {
            x: shelf,
            y: 0.,
            width: width - shelf,
            height,
        };
        if compact {
            layout.panes.push((active, area))
        } else {
            layout.place(tree, area)
        }
        layout
    }

    pub fn fits(&self, tree: &Tile) -> bool {
        let (width, height) = minimum(tree);
        self.width - self.shelf >= width && self.height >= height
    }

    /// Normalized bounds of the panes as they will appear when unfolded.
    pub fn overview(&self, tree: &Tile, target: PaneId) -> Vec<(Rect, bool)> {
        let (w, h) = minimum(tree);
        let width = w.max(self.width - self.shelf);
        let height = h.max(self.height);
        Self::new(width, height, 0., tree, target, false)
            .panes
            .into_iter()
            .map(|(pane, r)| {
                (
                    Rect {
                        x: r.x / width,
                        y: r.y / height,
                        width: r.width / width,
                        height: r.height / height,
                    },
                    pane == target,
                )
            })
            .collect()
    }

    fn place(&mut self, tree: &Tile, area: Rect) {
        match tree {
            Tile::Pane(id) => self.panes.push((*id, area)),
            Tile::Split {
                axis,
                fraction,
                children,
            } => {
                let (a, b) = minimum(&children[0]);
                let (c, d) = minimum(&children[1]);
                let (mut first, mut second) = (area, area);
                let offset = match axis {
                    Axis::Columns => {
                        first.width = (area.width * fraction)
                            .round()
                            .clamp(a, (area.width - c).max(a));
                        second.x += first.width;
                        second.width -= first.width;
                        second.x
                    }
                    Axis::Rows => {
                        first.height = (area.height * fraction)
                            .round()
                            .clamp(b, (area.height - d).max(b));
                        second.y += first.height;
                        second.height -= first.height;
                        second.y
                    }
                };
                self.dividers.push(Divider {
                    pane: children[1].first(),
                    axis: *axis,
                    area,
                    offset,
                });
                self.place(&children[0], first);
                self.place(&children[1], second);
            }
        }
    }

    /// Reveal a fresh pair from their common edge. Move the actual seam
    /// and give every pixel to one of the neighbours, including mid-frame.
    pub fn unfold(&mut self, from: PaneId, target: PaneId, progress: f32) {
        if progress >= 1. {
            return;
        }
        let (a, b) = (self.rect(from), self.rect(target));
        let horizontal = a.x != b.x;
        let leading = b.x < a.x || b.y < a.y;
        let span = if horizontal { b.width } else { b.height };
        let change = (span * (1. - progress)).round();
        let delta = if leading { -change } else { change };
        for (id, r) in &mut self.panes {
            if *id != from && *id != target {
                continue;
            }
            let grow = if *id == from { change } else { -change };
            let offset = if (*id == from) == leading { delta } else { 0. };
            if horizontal {
                r.x += offset;
                r.width += grow;
            } else {
                r.y += offset;
                r.height += grow;
            }
        }
        let successor = if leading { from } else { target };
        if let Some(d) = self.dividers.iter_mut().find(|d| d.pane == successor) {
            d.offset += delta;
        }
    }

    pub fn rect(&self, pane: PaneId) -> Rect {
        self.panes
            .iter()
            .find(|(id, _)| *id == pane)
            .map(|p| p.1)
            .unwrap_or(Rect {
                x: self.shelf,
                y: 0.,
                width: self.width - self.shelf,
                height: self.height,
            })
    }
    pub fn pane(&self, id: PaneId) -> f32 {
        self.rect(id).width
    }
    pub fn left_of(&self, id: PaneId) -> f32 {
        self.rect(id).x
    }
    pub fn top(&self, id: PaneId) -> f32 {
        self.rect(id).y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Direction;
    #[test]
    fn nested_dividers_share_the_window_and_fold_without_losing_positions() {
        let [a, b, c] = [PaneId(0), PaneId(1), PaneId(2)];
        let mut tree = Tile::Pane(a);
        tree.split(a, b, Direction::Right);
        tree.split(b, c, Direction::Down);
        let layout = Layout::new(1240., 768., 200., &tree, c, false);
        assert_eq!(layout.pane(a), 520.);
        assert_eq!(layout.left_of(c), 720.);
        assert_eq!(layout.top(c), 384.);
        assert_eq!(layout.dividers[1].fraction(0., 576.), 0.75);
        let small = Layout::new(390., 435., 0., &tree, c, false);
        assert_eq!(small.panes.len(), 1);
        assert_eq!(small.pane(c), 390.);
        let again = Layout::new(1240., 768., 200., &tree, c, false);
        assert_eq!(again.top(c), 384.);
        assert_eq!(again.rect(a).height, 768.);
    }

    #[test]
    fn stacked_panes_still_fit_at_phone_width() {
        let mut tree = Tile::Pane(PaneId(0));
        tree.split(PaneId(0), PaneId(1), Direction::Down);
        let layout = Layout::new(390., 435., 0., &tree, PaneId(0), false);
        assert_eq!(layout.panes.len(), 2);
        assert_eq!(
            layout.rect(PaneId(0)).height + layout.rect(PaneId(1)).height,
            435.
        );
    }
}
