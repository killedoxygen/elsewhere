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
    pub front: Slot,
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

pub(super) fn plan<T>(
    room: f32,
    face: f32,
    editing: bool,
    before: &[T],
    after: &[T],
    width: impl Fn(&T) -> f32,
) -> Plan {
    let desired = if editing { FIELD } else { face };
    let minimum = if editing {
        FIELD_PREFERRED
    } else {
        desired.min(TAB_PREFERRED)
    };
    let mut first = 0;
    let mut last = after.len();
    let occupied: f32 = before
        .iter()
        .chain(after)
        .map(|tab| width(tab) + BETWEEN)
        .sum();
    let mut available = room - END - occupied;
    // Account for overflow once. Each tab is visited at most twice even with
    // hundreds open. Hide the furthest neighbour first, on either side.
    while available < minimum && (first < before.len() || last > 0) {
        if first == 0 && last == after.len() {
            available -= MORE;
        }
        if before.len() - first > last {
            available += width(&before[first]) + BETWEEN;
            first += 1;
        } else {
            last -= 1;
            available += width(&after[last]) + BETWEEN;
        }
    }
    // Keep an existing tab visible before spending a slot on the shortcut.
    // New tab is also available in the pane menu.
    let add = available >= minimum + metric::CONTROL;
    if add {
        available -= metric::CONTROL;
    }
    let dropped = (first, after.len() - last);
    let mut x = 0.;
    let mut place = |width| {
        let slot = Slot { x, width };
        x += width + BETWEEN;
        slot
    };
    let before = before[first..].iter().map(&width).map(&mut place).collect();
    let front = place(desired.min(available.max(0.)));
    let after = after[..last].iter().map(width).map(place).collect();
    Plan {
        dropped,
        before,
        after,
        front,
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
                    let p = plan(
                        width - fixed,
                        246.,
                        editing,
                        &[78., 170.],
                        &[85., 116.],
                        |w| *w,
                    );
                    let used = p.width + p.controls_width() + fixed;
                    assert!(used <= width + 0.001, "{width}, {chrome}, {p:?}");
                    assert!(p.front.width >= 50. && p.front.width <= FIELD, "{p:?}");
                    assert!(p.dropped.0.abs_diff(p.dropped.1) <= 1);
                    let mut edge = 0.;
                    for s in &p.before {
                        assert!(s.x >= edge);
                        edge = s.x + s.width;
                    }
                    assert!(p.front.x >= edge);
                    edge = p.front.x + p.front.width;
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
        let room = END + 70. + BETWEEN + TAB_PREFERRED;
        let layout = |room| plan(room, 244., false, &[70.], &[], |w| *w);
        let p = layout(room);
        assert_eq!(
            (p.hidden(), p.add, p.front.width),
            (0, false, TAB_PREFERRED)
        );
        let p = layout(room + metric::CONTROL);
        assert_eq!((p.hidden(), p.add, p.front.width), (0, true, TAB_PREFERRED));
    }

    #[test]
    fn spare_space_never_stretches_a_tab_or_an_editor() {
        let layout = |editing| plan(2100., 185., editing, &[60.], &[130.], |w| *w);
        let p = layout(false);
        assert_eq!((p.front.width, p.hidden()), (185., 0));
        assert_eq!(layout(true).front.width, FIELD);
    }

    #[test]
    fn field_yields_to_a_real_window_edge() {
        let room = 132.;
        let p = plan(room, 200., true, &[], &[110.], |w| *w);
        assert_eq!(p.hidden(), 1);
        assert!(!p.add);
        assert_eq!(p.width + MORE, room);
        assert!(p.front.width < FIELD_PREFERRED);
    }
}
