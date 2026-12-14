//! Allocate real, measured slots before building the rail. The active tab is
//! bounded even in an empty, very wide window. At the other extreme the field
//! yields its preferred width before it can cover a window control.
use super::{SHOULDER, TUCK};
use kit::metric;

pub(super) const MORE: f32 = metric::CONTROL + 2.;
const BETWEEN: f32 = 2.;
const END: f32 = 6.;
const TUCK_PAD: f32 = 4.;
const FIELD: f32 = 360.;
const FIELD_PREFERRED: f32 = 200.;
const TAB_PREFERRED: f32 = 140.;

pub(super) struct Measured {
    pub room: f32,
    pub spare: Vec<f32>,
    pub before: Vec<f32>,
    pub after: Vec<f32>,
    /// Intrinsic width of the face without the curved shoulder.
    pub face: f32,
    pub editing: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Slot {
    pub x: f32,
    pub width: f32,
    pub tucked: bool,
}

#[derive(Debug)]
pub(super) struct Plan {
    pub dropped: (usize, usize),
    pub before: Vec<Slot>,
    pub after: Vec<Slot>,
    pub front_x: f32,
    pub front_width: f32,
    pub spared: usize,
    pub width: f32,
}

impl Plan {
    pub fn hidden(&self) -> usize {
        self.dropped.0 + self.dropped.1
    }
}

// The first neighbour on the right shares part of the curved shoulder.
fn offset(tucked: bool) -> f32 {
    if tucked { TUCK_PAD - TUCK } else { BETWEEN }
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
    let mut spare = 0;
    let mut available = m.room
        - SHOULDER
        - END
        - m.before.iter().map(|w| w + BETWEEN).sum::<f32>()
        - m.after
            .iter()
            .enumerate()
            .map(|(i, w)| w + offset(i == 0))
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
            available += m.after[last] + offset(last == 0);
        }
    }
    // Dropping the new-tab shortcut buys room for the label. Only drop
    // further actions when even a short name and its path menu would not fit.
    for &width in &m.spare {
        let required = if spare == 0 {
            minimum
        } else {
            minimum.min(82.)
        };
        if available >= required {
            break;
        }
        available += width;
        spare += 1;
    }
    let front_width = desired.min(available.max(0.));
    let mut x = 0.;
    let before = m.before[first..]
        .iter()
        .map(|&width| {
            let slot = Slot {
                x,
                width,
                tucked: false,
            };
            x += width + BETWEEN;
            slot
        })
        .collect();
    let front_x = x;
    x += front_width + SHOULDER;
    let after = m.after[..last]
        .iter()
        .enumerate()
        .map(|(i, &width)| {
            let tucked = i == 0;
            let slot = Slot {
                x: x + if tucked { -TUCK } else { BETWEEN },
                width: width + if tucked { TUCK_PAD } else { 0. },
                tucked,
            };
            x = slot.x + slot.width;
            slot
        })
        .collect();
    Plan {
        dropped: (first, m.after.len() - last),
        before,
        after,
        front_x,
        front_width,
        spared: spare,
        width: x + END,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{EDGE, OTHER_MAX};
    use super::*;
    use kit::window::{BUTTONS, LIGHTS};

    #[test]
    fn bounded_under_fractional_resize_and_native_window_controls() {
        for width in (300..=840).map(|i| i as f32 + 0.5) {
            // In a compact window the other pane keeps its own slot. Native
            // controls and the Transfers button must also fit at minimum width.
            for chrome in [
                LIGHTS + EDGE,
                EDGE * 2. + BUTTONS + 30.,
                EDGE * 2.,
                LIGHTS + EDGE + 30. + OTHER_MAX,
                EDGE * 2. + BUTTONS + 30. + OTHER_MAX,
            ] {
                if width < 390. && chrome > 200. {
                    continue;
                }
                for editing in [true, false] {
                    let m = Measured {
                        room: width - chrome - 4. * metric::CONTROL,
                        spare: vec![metric::CONTROL; 3],
                        before: vec![62., 154.],
                        after: vec![69., 100.],
                        face: 246.,
                        editing,
                    };
                    let p = plan(&m);
                    let more = if p.hidden() > 0 { MORE } else { 0. };
                    let used = p.width + more + chrome + 4. * metric::CONTROL
                        - m.spare[..p.spared].iter().sum::<f32>();
                    assert!(used <= width + 0.001, "{width}, {chrome}, {p:?}");
                    assert!(p.front_width >= 50. && p.front_width <= FIELD, "{p:?}");
                    assert!(p.dropped.0.abs_diff(p.dropped.1) <= 1);
                    let mut edge = 0.;
                    for s in &p.before {
                        assert!(s.x >= edge && !s.tucked);
                        edge = s.x + s.width;
                    }
                    assert!(p.front_x >= edge);
                    edge = p.front_x + p.front_width + SHOULDER;
                    for s in &p.after {
                        assert!(s.x >= edge - if s.tucked { TUCK } else { 0. });
                        edge = s.x + s.width;
                    }
                    assert_eq!(edge + END, p.width);
                }
            }
        }
    }

    #[test]
    fn spare_space_never_stretches_a_tab_or_an_editor() {
        let m = Measured {
            room: 2100.,
            before: vec![60.],
            after: vec![130.],
            spare: vec![],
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
            spare: vec![28.],
            face: 200.,
            editing: true,
        };
        let p = plan(&m);
        assert_eq!(p.hidden(), 1);
        assert_eq!(p.width + MORE, 160.);
        assert!(p.front_width < FIELD_PREFERRED);
    }
}
