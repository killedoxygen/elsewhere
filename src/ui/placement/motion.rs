//! Only the newest seam moves. If the edge changes, fold the old seam
//! back before revealing its replacement. Commands always use the requested
//! position immediately, even when two arrive between paints.
use super::Target;
use kit::motion::settle;
use std::time::Instant;

const OPEN: f32 = 0.165;
const RETRACT: f32 = 0.075;

#[derive(Default)]
pub(super) struct Slide {
    pub shown: Option<Target>,
    pub progress: f32,
    animation: Option<Animation>,
}

struct Animation {
    at: Instant,
    from: f32,
    closing: bool,
}

impl Slide {
    pub fn advance(&mut self, requested: Target, now: Instant, reduced: bool) -> bool {
        if reduced {
            self.shown = Some(requested);
            self.progress = 1.;
            self.animation = None;
            return false;
        }
        if self.shown != Some(requested) {
            if self.tween(true, now) {
                return true;
            }
            self.shown = Some(requested);
            self.animation = None;
        }
        self.tween(false, now)
    }

    fn tween(&mut self, closing: bool, now: Instant) -> bool {
        let (goal, duration) = if closing { (0., RETRACT) } else { (1., OPEN) };
        if self.progress == goal {
            self.animation = None;
            return false;
        }
        if self.animation.as_ref().is_none_or(|a| a.closing != closing) {
            self.animation = Some(Animation {
                at: now,
                from: self.progress,
                closing,
            });
        }
        let a = self.animation.as_ref().unwrap();
        let elapsed = now.duration_since(a.at).as_secs_f32();
        self.progress = a.from + (goal - a.from) * settle(elapsed / duration);
        self.progress != goal
    }
}
