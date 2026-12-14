//! Shared timing for the native controls. An entrance belongs to the mounted
//! element. A value that can reverse mid-gesture keeps its position and velocity.
use gpui::{prelude::*, *};
use std::time::{Duration, Instant};

/// Fast take-up, zero velocity at rest. No overshoot on text or hard edges.
pub fn settle(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}

pub fn entrance(ms: u64) -> Animation {
    Animation::new(Duration::from_millis(ms)).with_easing(settle)
}

/// Distances are in logical pixels. These offsets are relative to the final
/// layout, so the surrounding content never has to make room for an entrance.
#[derive(Clone, Copy)]
pub enum Reveal {
    Sheet,
    Inline,
    Next,
    Back,
    Hint,
}

impl Reveal {
    pub fn show(
        self,
        id: impl Into<ElementId>,
        content: impl Styled + IntoElement + 'static,
    ) -> impl IntoElement {
        let (ms, x, y, opacity) = match self {
            Self::Sheet => (168, 0., 8., 0.45),
            Self::Inline => (125, 0., 3., 0.62),
            Self::Next => (153, 10., 0., 0.55),
            Self::Back => (153, -10., 0., 0.55),
            Self::Hint => (100, 0., 0., 0.4),
        };
        content.with_animation(id, entrance(ms), move |view, t| {
            let left = 1. - t;
            view.relative()
                .left(px((x * left).round()))
                .top(px((y * left).round()))
                .opacity(1. - (1. - opacity) * left)
        })
    }
}

/// A menu comes from its anchor, including when it has to open upwards.
pub fn popover(id: &'static str, content: Div, below: bool, edge: f32) -> impl IntoElement {
    content.with_animation(id, entrance(122), move |view, t| {
        let inset = px(edge - (4. * (1. - t)).round());
        let view = if below {
            view.top(inset)
        } else {
            view.bottom(inset)
        };
        view.opacity(0.52 + 0.48 * t)
    })
}

/// Short, critically damped responses for changes in a control's state.
pub const CONTROL: SpringConfig = SpringConfig::new(2500., 100., 1.);

pub fn switch(on: bool) -> SpringAnimation<f32> {
    SpringAnimation::new(CONTROL)
        .to(f32::from(on))
        .with_epsilon(0.006)
}

/// For drawing and layout that need a value before building the element tree.
/// Like GPUI's element spring, the first observation is already at rest.
#[derive(Default)]
pub struct Response {
    last: Option<Instant>,
    target: f32,
    state: SpringState,
}

impl Response {
    /// Returns true only while a future frame can change the result.
    pub fn advance(&mut self, now: Instant, target: f32, spring: SpringConfig, snap: bool) -> bool {
        if let Some(last) = self.last.replace(now)
            && !snap
        {
            if self.target == target && self.state.position == target && self.state.velocity == 0. {
                return false;
            }
            // Time since the previous frame belongs to the previous target.
            // A click after a long idle period must still get a full response.
            self.state = spring.step(
                self.state,
                self.target,
                now.duration_since(last).as_secs_f32(),
            );
            self.target = target;
            if !spring.is_settled(self.state, target, 0.002) {
                return true;
            }
        }
        self.target = target;
        self.state = SpringState {
            position: target,
            velocity: 0.,
        };
        false
    }

    pub fn value(&self) -> f32 {
        self.state.position
    }
}

/// Draw behind the contents of a button. The button owns the hit area and
/// keyboard handling. The sole extra hitbox observes hover through GPUI, so
/// covered controls never light up behind a sheet or menu.
pub(crate) fn hover_fill(color: Rgba, radius: f32) -> impl IntoElement {
    canvas(
        |bounds, w, _| w.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hit, w, cx| {
            let over = hit.is_hovered(w);
            let id = hit.id;
            let view = w.current_view();
            w.on_mouse_event(move |_: &MouseMoveEvent, phase, w, cx| {
                if phase == DispatchPhase::Capture && id.is_hovered(w) != over {
                    cx.notify(view)
                }
            });
            let amount = w.with_global_id("hover-fill".into(), |key, w| {
                w.with_element_state(key, |state: Option<Response>, w| {
                    let mut response = state.unwrap_or_default();
                    if response.advance(
                        Instant::now(),
                        f32::from(over),
                        CONTROL,
                        cx.reduce_motion(),
                    ) {
                        w.request_animation_frame();
                    }
                    (response.value(), response)
                })
            });
            if amount > 0. {
                let ink = Rgba {
                    a: color.a * amount,
                    ..color
                };
                w.paint_quad(fill(bounds, ink).corner_radii(px(radius)));
            }
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::{CONTROL, Duration, Instant, Response};

    #[test]
    fn response_retargets_without_jumping_and_stops() {
        let now = Instant::now();
        let mut r = Response::default();
        let mut drive = |ms, target, snap| {
            let moving = r.advance(now + Duration::from_millis(ms), target, CONTROL, snap);
            (moving, r.value())
        };
        assert_eq!(drive(0, 0., false), (false, 0.));
        assert_eq!(drive(5000, 1., false), (true, 0.));
        let (_, half) = drive(5030, 1., false);
        assert!(half > 0. && half < 1.);
        assert_eq!(drive(5030, 0., false), (true, half));
        assert_eq!(drive(5260, 0., false), (false, 0.));
        assert_eq!(drive(5280, 1., true), (false, 1.));
        assert_eq!(drive(5290, 1., false), (false, 1.));
    }

    #[test]
    fn response_is_independent_of_render_rate() {
        let now = Instant::now();
        let sample = |step| {
            let mut r = Response::default();
            r.advance(now, 0., CONTROL, false);
            for ms in (0..=96).step_by(step) {
                r.advance(now + Duration::from_millis(ms), 1., CONTROL, false);
            }
            r.value()
        };
        assert!((sample(8) - sample(16)).abs() < 0.00001);
        assert!((sample(8) - sample(48)).abs() < 0.00001);
    }
}
