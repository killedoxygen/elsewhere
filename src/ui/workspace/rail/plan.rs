//! Where everything on a rail goes, worked out from measured widths alone. Nothing here
//! draws, so the rules can be tested without a window. As room runs out things give way
//! in one order: the parts of the path above the folder, then the tabs behind, then the
//! host's name, then the controls that have another way in. The folder's own name is
//! shortened only when all of that has gone, and no two things are ever given one place.
use super::{FIELD, GAP, SHOULDER, TUCK};
use kit::metric;

/// The button that stands for tabs with no room, and the space after it.
const MORE: f32 = metric::CONTROL + 2.;
/// What a front tab takes besides its glyph, host and path: its end, its shoulder, and
/// the space the group keeps after it.
const AROUND: f32 = 6. + SHOULDER + 8. + 2.;

/// The measured widths a rail is laid out from.
pub(super) struct Measured {
    /// The rail's width, less what stands before the tabs and after them.
    pub room: f32,
    /// The front tab's glyph.
    pub head: f32,
    /// The host's name on the front tab with the space before it, or nothing.
    pub host: f32,
    /// Controls beside the tabs that can be put away, in the order they go.
    pub spare: Vec<f32>,
    /// The tabs standing before the front one and after it, in order.
    pub before: Vec<f32>,
    pub after: Vec<f32>,
    /// Each part of the front tab's path. The last is the folder itself.
    pub steps: Vec<f32>,
    /// A slash between two parts, with its margins.
    pub slash: f32,
    /// The ellipsis that stands for parts left out, with the slash after it.
    pub dots: f32,
    /// The front tab is a field being typed in.
    pub editing: bool,
}

/// A tab behind the front one, placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Slot {
    pub x: f32,
    pub width: f32,
    /// It starts under the front tab's shoulder.
    pub tucked: bool,
}

#[derive(Debug, PartialEq)]
pub(super) struct Plan {
    /// Tabs that went into the menu: this many from the start of those before the front
    /// one, and this many from the end of those after it.
    pub dropped: (usize, usize),
    /// The tabs that stayed, in order.
    pub before: Vec<Slot>,
    pub after: Vec<Slot>,
    pub front_x: f32,
    pub front_width: f32,
    /// How many parts of the path show, counted from its end.
    pub shown: usize,
    /// An ellipsis stands for the parts left out.
    pub elided: bool,
    /// The host's name is written on the front tab.
    pub host: bool,
    /// How many of the spare controls were put away.
    pub spared: usize,
    /// What the folder's own name gives up, when nothing else is left to.
    pub squeeze: f32,
    /// The whole group, from the first tab to the space after the last.
    pub width: f32,
}

impl Plan {
    pub fn hidden(&self) -> usize {
        self.dropped.0 + self.dropped.1
    }
}

pub(super) fn plan(m: &Measured) -> Plan {
    let total = m.steps.len();
    // The tabs still on the rail are `before[first..]` and `after[..last]`.
    let (mut first, mut last) = (0, m.after.len());
    let (mut host, mut spared) = (m.host, 0);
    let left = |first: usize, last: usize, host: f32, spared: usize| {
        let tabs: f32 = m.before[first..]
            .iter()
            .chain(&m.after[..last])
            .map(|width| width + 2.)
            .sum();
        let tuck = if last == 0 { 0. } else { 4. - TUCK - 2. };
        let more = if first > 0 || last < m.after.len() {
            MORE
        } else {
            0.
        };
        let freed: f32 = m.spare[..spared].iter().sum();
        m.room + freed - m.head - host - AROUND - tabs - tuck - more
    };
    // The folder's own name always shows. Tabs that leave no room for even that go into
    // the menu, the ones furthest from the front first.
    let least = if m.editing {
        FIELD.0 - m.head - m.host
    } else {
        m.steps.last().map_or(0., |name| GAP + name)
    };
    while left(first, last, host, spared) < least {
        if m.before.len() - first > last {
            first += 1
        } else if last > 0 {
            last -= 1
        } else if host > 0. && !m.editing {
            host = 0.
        } else if spared < m.spare.len() {
            spared += 1
        } else {
            break;
        }
    }
    let room = left(first, last, host, spared);
    let squeeze = if m.editing {
        0.
    } else {
        (least - room).max(0.)
    };
    let head = m.head + host;

    // The most trailing parts that fit, with an ellipsis standing for what was left out.
    let (mut shown, mut path, mut elided) = (total, 0., false);
    while shown > 0 {
        let parts: f32 =
            m.steps[total - shown..].iter().sum::<f32>() + m.slash * (shown as f32 - 1.);
        let cut = shown < total;
        let whole = parts + if cut { m.dots } else { 0. };
        if GAP + whole <= room {
            (path, elided) = (whole, cut);
            break;
        }
        if shown == 1 {
            path = parts - squeeze;
            break;
        }
        shown -= 1;
    }
    let front_width = if m.editing {
        (head + room).clamp(FIELD.0, FIELD.1)
    } else {
        head + if total > 0 { GAP + path } else { 0. } + 6.
    };

    // Tabs behind first, then the front tab and its shoulder, then the rest.
    let mut x = 0.;
    let before = m.before[first..]
        .iter()
        .map(|&width| {
            let slot = Slot {
                x,
                width,
                tucked: false,
            };
            x += width + 2.;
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
                x: if tucked { x - TUCK } else { x + 2. },
                width: width + if tucked { 4. } else { 0. },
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
        shown,
        elided,
        host: host > 0.,
        spared,
        squeeze,
        width: x + 8.,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two tabs before the front one and two after, on a path four parts deep.
    fn measured(room: f32) -> Measured {
        Measured {
            room,
            head: 34.,
            host: 52.,
            spare: vec![32., 28.],
            before: vec![80., 96.],
            after: vec![70., 88.],
            steps: vec![9., 60., 48., 42.],
            slash: 17.,
            dots: 27.,
            editing: false,
        }
    }

    #[test]
    fn with_room_everything_shows() {
        let plan = plan(&measured(900.));
        assert_eq!((plan.shown, plan.elided, plan.hidden()), (4, false, 0));
        assert_eq!((plan.before.len(), plan.after.len()), (2, 2));
    }

    #[test]
    fn the_path_gives_way_before_any_tab_does() {
        for room in (150..900).step_by(3) {
            let whole = measured(room as f32);
            let plan = plan(&whole);
            // The parts above the folder never cost a tab its place: the same tabs stay
            // as would with the folder's name alone.
            let name_alone = super::plan(&Measured {
                steps: vec![42.],
                ..measured(room as f32)
            });
            assert_eq!(plan.dropped, name_alone.dropped, "at {room}");
            // Parts left out are stood for by an ellipsis, unless only the folder's own
            // name is left and there is no room for one beside it.
            assert!(!plan.elided || plan.shown < 4);
            assert!(plan.elided || plan.shown == 4 || plan.shown == 1);
        }
    }

    #[test]
    fn tabs_leave_from_the_far_ends_first() {
        let mut dropped = (0, 0);
        for room in (150..900).rev().step_by(2) {
            let next = plan(&measured(room as f32)).dropped;
            assert!(next.0 >= dropped.0 && next.1 >= dropped.1);
            // Never two from one end while the other still has both of its own.
            assert!(next.0.abs_diff(next.1) <= 1, "{next:?}");
            dropped = next;
        }
        assert_eq!(dropped, (2, 2));
    }

    #[test]
    fn nothing_overlaps_and_nothing_overruns() {
        for room in (40..1200).step_by(5) {
            let m = measured(room as f32);
            let plan = plan(&m);
            assert!(plan.shown >= 1, "the folder's name went at {room}");
            let mut edge = 0.;
            for slot in &plan.before {
                assert!(slot.x >= edge && !slot.tucked);
                edge = slot.x + slot.width;
            }
            assert!(plan.front_x >= edge);
            edge = plan.front_x + plan.front_width + SHOULDER;
            for slot in &plan.after {
                // Only the first tab after the front one starts under its shoulder.
                assert!(slot.x >= edge - if slot.tucked { TUCK } else { 0. });
                edge = slot.x + slot.width;
            }
            assert!(plan.width >= edge);
            // Whatever the room, what is drawn fits in it: the group, the button for
            // tabs with no place, and the room the controls put away gave back.
            let more = if plan.hidden() > 0 { MORE } else { 0. };
            let freed: f32 = m.spare[..plan.spared].iter().sum();
            assert!(plan.width + more <= m.room + freed, "overran at {room}");
        }
    }

    #[test]
    fn a_field_keeps_its_least_width_and_stops_growing() {
        let editing = |room: f32| {
            plan(&Measured {
                editing: true,
                ..measured(room)
            })
        };
        assert_eq!(editing(2000.).front_width, FIELD.1);
        // Tabs make way for a field, which then takes what they leave, within its limits.
        let narrow = editing(420.);
        assert!(narrow.hidden() > 0);
        assert!((FIELD.0..=FIELD.1).contains(&narrow.front_width));
        let least = editing(150.);
        assert_eq!(least.front_width, FIELD.0);
        // A field is given its least width whole: controls make way, the host's room stays.
        assert!(least.host && least.spared == 2);
    }

    #[test]
    fn a_folder_with_no_path_is_its_glyph_alone() {
        let plan = plan(&Measured {
            steps: Vec::new(),
            before: Vec::new(),
            after: Vec::new(),
            ..measured(400.)
        });
        assert_eq!((plan.shown, plan.front_x, plan.front_width), (0, 0., 92.));
    }

    #[test]
    fn things_give_way_in_one_order() {
        // How far each rule has gone: parts left out, tabs, the host, controls, the name.
        let stage = |room: f32| {
            let plan = plan(&measured(room));
            (
                4 - plan.shown,
                plan.hidden(),
                usize::from(!plan.host),
                plan.spared,
                usize::from(plan.squeeze > 0.),
            )
        };
        let mut before = stage(1200.);
        assert_eq!(before, (0, 0, 0, 0, 0));
        for room in (40..1200).rev().step_by(2) {
            let now = stage(room as f32);
            let (_, tabs, host, spared, squeezed) = now;
            // Nothing later in the order starts before everything earlier has gone.
            assert!(
                host == 0 || tabs == 4,
                "the host went before the tabs at {room}"
            );
            assert!(
                spared == 0 || host == 1,
                "a control went before the host at {room}"
            );
            assert!(
                squeezed == 0 || spared == 2,
                "the name gave way first at {room}"
            );
            // And what has gone stays gone as the room goes on shrinking.
            assert!(
                now.1 >= before.1 && now.2 >= before.2 && now.3 >= before.3 && now.4 >= before.4
            );
            before = now;
        }
        assert_eq!(before, (3, 4, 1, 2, 1));
    }
}
