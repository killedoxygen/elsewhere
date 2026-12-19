//! Animate measured positions in the rail, independently of folder loading.
//! Reversing a transition retains each tab's current position and velocity.
use super::{HashMap, Slot, TabId, plan::Plan};
use gpui::SpringConfig;
use kit::motion::Response;
use std::time::Instant;

const SLIDE: SpringConfig = SpringConfig::new(1936., 88., 1.);
#[derive(Default)]
struct Frame {
    x: Response,
    width: Response,
    visible: bool,
}

#[derive(Default)]
pub(in crate::ui) struct RailMotion {
    width: Response,
    front: Frame,
    behind: HashMap<TabId, Frame>,
    room: f32,
}

impl RailMotion {
    pub(super) fn animate(
        &mut self,
        plan: &mut Plan,
        behind: impl Iterator<Item = TabId>,
        now: Instant,
        room: f32,
        snap: bool,
    ) -> bool {
        let snap = snap || self.room != room;
        self.room = room;
        let mut moving = self.width.advance(now, plan.width, SLIDE, snap);
        plan.width = self.width.value().clamp(0., room.max(0.));
        let mut slide = |frame: &mut Frame, slot: &mut Slot| {
            moving |= frame.x.advance(now, slot.x, SLIDE, snap);
            moving |= frame.width.advance(now, slot.width, SLIDE, snap);
            slot.x = frame.x.value();
            slot.width = frame.width.value();
        };
        // The highlight keeps its velocity when the active tab changes.
        slide(&mut self.front, &mut plan.front);
        for (id, slot) in behind.zip(plan.before.iter_mut().chain(&mut plan.after)) {
            let frame = self.behind.entry(id).or_default();
            frame.visible = true;
            slide(frame, slot);
        }
        self.behind
            .retain(|_, frame| std::mem::take(&mut frame.visible));
        moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    fn plan(w: f32) -> Plan {
        Plan {
            dropped: (0, 0),
            before: vec![],
            after: vec![],
            front: Slot { x: 0., width: w },
            add: false,
            width: w + 30.,
        }
    }
    #[test]
    fn the_active_location_slides_out_and_back_on_a_rapid_open_close() {
        let mut rail = RailMotion::default();
        let now = Instant::now();
        let mut sample = |ms, opened| {
            let mut p = plan(120.);
            if opened {
                p.before.push(Slot { x: 0., width: 90. });
                p.front.x = 92.;
                p.width += 92.;
            }
            rail.animate(
                &mut p,
                opened.then_some(1).into_iter(),
                now + Duration::from_millis(ms),
                420.,
                false,
            );
            p.front.x
        };
        assert_eq!(sample(0, false), 0.);
        assert_eq!(sample(30, true), 0.);
        let mid = sample(70, true);
        assert!(mid > 0. && mid < 92.);
        assert_eq!(sample(70, false), mid);
        assert!(sample(120, false) < mid);
    }

    #[test]
    fn a_rename_can_reverse_without_jumping_and_reduced_motion_settles_now() {
        let mut rail = RailMotion::default();
        let now = Instant::now();
        let mut sample = |ms, w, snap| {
            let mut p = plan(w);
            rail.animate(
                &mut p,
                std::iter::empty(),
                now + Duration::from_millis(ms),
                450.,
                snap,
            );
            p.front.width
        };
        assert_eq!(sample(0, 100., false), 100.);
        assert_eq!(sample(500, 210., false), 100.);
        let mid = sample(540, 210., false);
        assert!(mid > 100. && mid < 210.);
        assert_eq!(sample(540, 100., false), mid);
        assert_eq!(sample(550, 110., true), 110.);
    }
}
