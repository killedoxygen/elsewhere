use super::{Direction, Folders, Layout, PaneId, Placement, Target};
use Direction::*;

fn single() -> Folders {
    let home = explorer::Location::Local(".".into());
    let mut f = Folders::new(home.clone(), home);
    f.join();
    f
}

fn show(plan: &mut Placement, f: &Folders, width: f32, height: f32) -> Layout {
    plan.slide
        .advance(plan.target, std::time::Instant::now(), true);
    plan.measure(f, width, height, 0.)
}

#[test]
fn with_one_folder_any_sequence_uses_two_whole_halves() {
    let f = single();
    let layout = Layout::new(1200., 800., 0., &f.tree, f.active, false);
    let mut plan = Placement::new(f.active, &f, &layout);
    for edge in [Right, Up, Left, Down, Down, Right, Left, Up] {
        plan.steer(edge);
        let real = show(&mut plan, &f, 1200., 800.);
        let slot = plan.slot.unwrap();
        let expected = match edge {
            Right => (600., 0., 600., 800.),
            Left => (0., 0., 600., 800.),
            Up => (0., 0., 1200., 400.),
            Down => (0., 400., 1200., 400.),
        };
        assert_eq!((slot.x, slot.y, slot.width, slot.height), expected);
        let base = real.rect(f.active);
        assert_eq!(
            base.width * base.height + slot.width * slot.height,
            1200. * 800.
        );
        assert_eq!(real.dividers.len(), 1);
    }
    plan.undo();
    assert_eq!(plan.target.edge, Left);
}

#[test]
fn right_then_up_splits_a_real_right_neighbour_and_shows_the_committed_geometry() {
    let mut f = single();
    let source = f.active;
    let right = f.split(source, crate::model::Axis::Columns);
    let base = Layout::new(1400., 800., 0., &f.tree, source, false);
    let mut plan = Placement::new(source, &f, &base);
    plan.steer(Right);
    plan.steer(Up);
    assert_eq!(
        plan.target,
        Target {
            pane: right,
            edge: Up
        }
    );
    let preview = show(&mut plan, &f, 1400., 800.);
    assert_eq!(preview.rect(source).height, 800.);
    assert_eq!(preview.rect(right).y, 400.);
    let slot = plan.slot.unwrap();
    let id = f.place(source, plan.target.pane, plan.target.edge);
    let final_layout = Layout::new(1400., 800., 0., &f.tree, id, false);
    let added = final_layout.rect(id);
    assert_eq!(
        (added.x, added.y, added.width, added.height),
        (slot.x, slot.y, slot.width, slot.height)
    );
    assert_eq!(f.pane_count(), 3);
    assert_eq!(f.other(id), Some(source));
}

#[test]
fn corner_drags_choose_one_edge_of_the_pane_under_the_pointer() {
    let mut f = single();
    let source = f.active;
    let right = f.split(source, crate::model::Axis::Columns);
    let base = Layout::new(1460., 800., 180., &f.tree, source, false);
    let at = |x, y| Target::at(&base.panes, x, y);
    assert_eq!(
        at(1390., 20.),
        Some(Target {
            pane: right,
            edge: Up
        })
    );
    assert_eq!(
        at(1440., 80.),
        Some(Target {
            pane: right,
            edge: Right
        })
    );
    assert_eq!(
        at(196., 760.),
        Some(Target {
            pane: source,
            edge: Left
        })
    );
    assert_eq!(
        at(600., 780.),
        Some(Target {
            pane: source,
            edge: Down
        })
    );
    assert!(at(500., 400.).is_none());
    assert!(at(140., 400.).is_none());
}

#[test]
fn a_folded_window_still_shows_just_one_new_destination() {
    let f = single();
    let layout = Layout::new(400., 420., 0., &f.tree, f.active, false);
    let mut plan = Placement::new(f.active, &f, &layout);
    assert_eq!(plan.target.edge, Down);
    plan.steer(Right);
    plan.steer(Left);
    assert!(show(&mut plan, &f, 400., 420.).compact);
    assert_eq!(plan.overview.len(), 2);
    assert!(plan.overview[0].1);
    assert!(!plan.measure(&f, 1400., 800., 200.).compact);
    assert!(plan.overview.is_empty());
    assert_eq!(plan.slot.unwrap().x, 200.);
}

#[test]
fn rapid_reversals_preserve_the_divider_and_reduced_motion_settles_without_another_frame() {
    use std::time::{Duration, Instant};
    let mut slide = super::motion::Slide::default();
    let target = |edge| Target {
        pane: PaneId::FIRST,
        edge,
    };
    let now = Instant::now();
    let at = |ms| now + Duration::from_millis(ms);
    assert!(slide.advance(target(Right), at(0), false));
    assert!(slide.advance(target(Right), at(50), false));
    let before = slide.progress;
    assert!(slide.advance(target(Left), at(50), false));
    assert_eq!(slide.progress, before);
    assert!(slide.advance(target(Left), at(80), false));
    let returning = slide.progress;
    assert!(returning < before);
    assert!(slide.advance(target(Right), at(80), false));
    assert_eq!(slide.progress, returning);
    assert!(!slide.advance(target(Right), at(350), false));
    assert_eq!(slide.shown, Some(target(Right)));
    assert!(!slide.advance(target(Down), at(351), true));
    assert_eq!(slide.shown, Some(target(Down)));
    assert_eq!(slide.progress, 1.);
}

#[test]
fn real_and_draft_panes_share_every_pixel_during_a_split() {
    let f = single();
    let base = Layout::new(1201., 701., 200., &f.tree, f.active, false);
    for edge in [Right, Up, Down, Left] {
        let mut plan = Placement::new(f.active, &f, &base);
        plan.steer(edge);
        plan.slide
            .advance(plan.target, std::time::Instant::now(), true);
        for amount in [0., 0.13, 0.5, 0.93, 1.] {
            plan.slide.progress = amount;
            let l = plan.measure(&f, 1201., 701., 200.);
            let source = l.rect(f.active);
            let dest = plan.slot.unwrap();
            assert_eq!(
                source.width * source.height + dest.width * dest.height,
                1001. * 701.
            );
            let seam = l.dividers[0].offset;
            let (a, b) = if matches!(edge, Left | Up) {
                (dest, source)
            } else {
                (source, dest)
            };
            if matches!(edge, Left | Right) {
                assert_eq!(
                    (a.x, a.x + a.width, b.x, b.x + b.width),
                    (200., seam, seam, 1201.)
                );
            } else {
                assert_eq!(
                    (a.y, a.y + a.height, b.y, b.y + b.height),
                    (0., seam, seam, 701.)
                );
            }
        }
    }
}
