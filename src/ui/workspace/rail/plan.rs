//! Allocate real, measured slots before building the rail. The active tab is
//! bounded even in an empty, very wide window. At the other extreme the field
//! yields its preferred width before it can cover a window control.
use kit::metric;

pub(super) const MORE: f32 = metric::CONTROL + 2.;
const BETWEEN: f32 = 2.;
const END: f32 = 6.;
const FIELD: f32 = 360.;
const FIELD_PREFERRED: f32 = 200.;
// Leave space for a complete connection title before fitting neighbours.
const TAB_PREFERRED: f32 = 160.;

pub(super) struct Measured {
    pub room: f32,
    pub before: Vec<f32>,
    pub after: Vec<f32>,
    /// Width of the location label and controls.
    pub face: f32,
    pub editing: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Slot {
    pub x: f32,
    pub width: f32,
}

#[derive(Debug)]
pub(super) struct Plan {
    pub dropped: (usize, usize),
    pub before: Vec<Slot>,
    pub after: Vec<Slot>,
    pub front_x: f32,
    pub front_width: f32,
    pub add: bool,
    pub width: f32,
}

impl Plan {
    pub fn controls_width(&self) -> f32 {
        let overflow = if self.hidden() > 0 { MORE } else { 0. };
        overflow + if self.add { metric::CONTROL } else { 0. }
    }

    pub fn hidden(&self) -> usize {
        self.dropped.0 + self.dropped.1
    }
}

pub(super) fn plan(m: &Measured) -> Plan {
    let desired = if m.editing { FIELD } else { m.face };
    let minimum = if m.editing {
        FIELD_PREFERRED
    } else {
        desired.min(TAB_PREFERRED)
    };
    let mut first = 0;
    let mut last = m.after.len();
    let mut available = m.room
        - END
        - m.before
            .iter()
            .chain(&m.after)
            .map(|w| w + BETWEEN)
            .sum::<f32>();
    // Account for overflow once. Each tab is visited at most twice even with
    // hundreds open. Hide the furthest neighbour first, on either side.
    while available < minimum && (first < m.before.len() || last > 0) {
        if first == 0 && last == m.after.len() {
            available -= MORE;
        }
        if m.before.len() - first > last {
            available += m.before[first] + BETWEEN;
            first += 1;
        } else {
            last -= 1;
            available += m.after[last] + BETWEEN;
        }
    }
    // Keep an existing tab visible before spending a slot on the shortcut.
    // New tab is also available in the pane menu.
    let add = available >= minimum + metric::CONTROL;
    if add {
        available -= metric::CONTROL;
    }
    let front_width = desired.min(available.max(0.));
    let mut x = 0.;
    let mut place = |&width: &f32| {
        let slot = Slot { x, width };
        x += width + BETWEEN;
        slot
    };
    let before = m.before[first..].iter().map(&mut place).collect();
    let front_x = place(&front_width).x;
    let after = m.after[..last].iter().map(place).collect();
    Plan {
        dropped: (first, m.after.len() - last),
        before,
        after,
        front_x,
        front_width,
        add,
        width: x - BETWEEN + END,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{EDGE, OTHER_MAX, tools};
    use super::*;
    use kit::window::{BUTTONS, LIGHTS};

    #[test]
    fn bounded_under_fractional_resize_and_native_window_controls() {
        for width in (300..=840).map(|i| i as f32 + 0.5) {
            // Reserve room for window controls and any compact peer.
            for (chrome, compact) in [
                (LIGHTS + EDGE + metric::CONTROL + 6., false),
                (EDGE * 2. + BUTTONS, false),
                (EDGE * 2., false),
                (LIGHTS + EDGE + OTHER_MAX, true),
                (EDGE * 2. + BUTTONS + OTHER_MAX, true),
            ] {
                if width < 390. && compact {
                    continue;
                }
                for editing in [true, false] {
                    let mut fixed = chrome + metric::CONTROL; // More
                    if !editing {
                        fixed += 2. * metric::CONTROL + tools::UP_GAP; // Up and View
                        if !compact && width >= tools::EXPAND_FROM {
                            fixed += 4. * metric::CONTROL; // History, New folder and Search
                        }
                        if !compact && width >= metric::COMPACT_BELOW {
                            fixed += tools::SPLIT;
                        }
                    }
                    let m = Measured {
                        room: width - fixed,
                        before: vec![78., 170.],
                        after: vec![85., 116.],
                        face: 246.,
                        editing,
                    };
                    let p = plan(&m);
                    let used = p.width + p.controls_width() + fixed;
                    assert!(used <= width + 0.001, "{width}, {chrome}, {p:?}");
                    assert!(p.front_width >= 50. && p.front_width <= FIELD, "{p:?}");
                    assert!(p.dropped.0.abs_diff(p.dropped.1) <= 1);
                    let mut edge = 0.;
                    for s in &p.before {
                        assert!(s.x >= edge);
                        edge = s.x + s.width;
                    }
                    assert!(p.front_x >= edge);
                    edge = p.front_x + p.front_width;
                    for s in &p.after {
                        assert!(s.x >= edge);
                        edge = s.x + s.width;
                    }
                    assert_eq!(edge + END, p.width);
                }
            }
        }
    }

    #[test]
    fn a_visible_neighbour_has_priority_over_the_add_shortcut() {
        let m = Measured {
            room: END + 70. + BETWEEN + TAB_PREFERRED,
            before: vec![70.],
            after: vec![],
            face: 244.,
            editing: false,
        };
        let p = plan(&m);
        assert_eq!(
            (p.hidden(), p.add, p.front_width),
            (0, false, TAB_PREFERRED)
        );
        let p = plan(&Measured {
            room: m.room + metric::CONTROL,
            ..m
        });
        assert_eq!((p.hidden(), p.add, p.front_width), (0, true, TAB_PREFERRED));
    }

    #[test]
    fn spare_space_never_stretches_a_tab_or_an_editor() {
        let m = Measured {
            room: 2100.,
            before: vec![60.],
            after: vec![130.],
            face: 185.,
            editing: false,
        };
        let p = plan(&m);
        assert_eq!((p.front_width, p.hidden()), (185., 0));
        assert_eq!(plan(&Measured { editing: true, ..m }).front_width, FIELD);
    }

    #[test]
    fn field_yields_to_a_real_window_edge() {
        let m = Measured {
            room: 132.,
            before: vec![],
            after: vec![110.],
            face: 200.,
            editing: true,
        };
        let p = plan(&m);
        assert_eq!(p.hidden(), 1);
        assert!(!p.add);
        assert_eq!(p.width + MORE, m.room);
        assert!(p.front_width < FIELD_PREFERRED);
    }
}
