//! Tab geometry depends only on the pane and the number of open tabs.
//! Selecting a visible tab never scrolls its neighbours.
use kit::metric;

pub(super) const MORE: f32 = metric::CONTROL + 2.;
pub(super) const BETWEEN: f32 = 2.;
const END: f32 = 6.;
const TAB: f32 = 160.;
const MIN: f32 = 90.;

#[derive(Debug)]
pub(super) struct Plan {
    pub first: usize,
    pub visible: usize,
    pub hidden: usize,
    pub width: f32,
    pub add: bool,
    pub free: f32,
}

pub(super) fn plan(room: f32, count: usize, active: usize, first: usize) -> Plan {
    debug_assert!(active < count);
    let mut available = room - END + BETWEEN;
    let fits = |space: f32| ((space / (MIN + BETWEEN)) as usize).max(1);
    // Keep New tab available in crowded panes. At the smallest window
    // sizes the active tab and the overflow menu take precedence.
    let overflow = count > fits(available - metric::CONTROL);
    if overflow {
        available -= MORE;
    }
    let add = available >= MIN + BETWEEN + metric::CONTROL;
    if add {
        available -= metric::CONTROL;
    }
    let visible = count.min(fits(available));
    let first = first.clamp(
        (active + 1).saturating_sub(visible),
        active.min(count - visible),
    );
    let width = (available / visible as f32 - BETWEEN).clamp(0., TAB);
    Plan {
        first,
        visible,
        hidden: count - visible,
        width,
        add,
        free: (available - visible as f32 * (width + BETWEEN)).max(0.),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{EDGE, OTHER, tools};
    use super::*;
    use kit::window::{BUTTONS, LIGHTS};

    #[test]
    fn bounded_under_fractional_resize_and_native_window_controls() {
        for width in (300..=840).map(|i| i as f32 + 0.5) {
            for (chrome, compact) in [
                (LIGHTS + EDGE + metric::CONTROL + 6., false),
                (EDGE * 2. + BUTTONS, false),
                (EDGE * 2., false),
                (LIGHTS + EDGE + OTHER, true),
                (EDGE * 2. + BUTTONS + OTHER, true),
            ] {
                if width < 390. && compact {
                    continue;
                }
                let expanded = !compact && width >= tools::EXPAND_FROM;
                let mut fixed = chrome
                    + tools::navigation_width(expanded)
                    + if expanded { 4. } else { 2. } * metric::CONTROL;
                if !compact && width >= metric::COMPACT_BELOW {
                    fixed += tools::SPLIT;
                }
                for count in [1, 2, 5, 200] {
                    let p = plan(width - fixed, count, count - 1, 0);
                    let used = fixed + p.visible as f32 * (p.width + BETWEEN) - BETWEEN
                        + END
                        + if p.add { metric::CONTROL } else { 0. }
                        + if p.hidden > 0 { MORE } else { 0. };
                    assert!(
                        (used + p.free - width).abs() < 0.001,
                        "{width}, {chrome}, {p:?}"
                    );
                    assert!((50. ..=TAB).contains(&p.width), "{p:?}");
                    assert_eq!(p.first + p.visible, count);
                    assert_eq!(p.hidden + p.visible, count);
                }
            }
        }
    }

    #[test]
    fn switching_between_visible_tabs_keeps_the_same_slots() {
        for room in [216., 360., 505., 820., 2000.] {
            for count in 1..=16 {
                for active in 0..count {
                    let p = plan(room, count, active, usize::MAX);
                    assert!((p.first..p.first + p.visible).contains(&active));
                    for target in p.first..p.first + p.visible {
                        let next = plan(room, count, target, p.first);
                        assert_eq!(
                            (next.first, next.width, next.visible),
                            (p.first, p.width, p.visible)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn scroll_only_far_enough_to_reveal_the_selected_tab() {
        let p = plan(400., 10, 0, 0);
        assert_eq!(p.visible, 3);
        assert_eq!(plan(400., 10, 3, p.first).first, 1);
        assert_eq!(plan(400., 10, 1, 3).first, 1);
        assert_eq!(plan(400., 2, 1, 7).first, 0);
        assert_eq!(plan(800., 2, 0, 0).width, TAB);
    }
}
