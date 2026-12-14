//! Animate the fill of visible transfers. The label always shows measured bytes.
use gpui::{prelude::*, *};
use std::time::Instant;

struct Fill {
    fraction: f32,
    at: Instant,
}

impl Fill {
    fn advance(&mut self, measured: f32, width: f32, now: Instant) -> bool {
        // A sample may arrive after a long pause. Ease into it over a few frames.
        let seconds = (now - self.at).as_secs_f32().min(0.033);
        self.at = now;
        let gap = (measured - self.fraction) * (-seconds / 0.030).exp2();
        if gap * width <= 0.5 {
            // Snap subpixel changes and resets (for example after a retry).
            self.fraction = measured;
            false
        } else {
            self.fraction = measured - gap;
            true
        }
    }
}

pub fn progress_fill(id: u64, measured: f32, color: Rgba, reduce_motion: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let fraction = if reduce_motion {
                measured
            } else {
                window.with_global_id(("progress", id).into(), |key, window| {
                    window.with_element_state(key, |previous: Option<Fill>, window| {
                        let now = Instant::now();
                        let mut fill = previous.unwrap_or(Fill {
                            fraction: measured,
                            at: now,
                        });
                        if fill.advance(measured, bounds.size.width.into(), now) {
                            window.request_animation_frame();
                        }
                        (fill.fraction, fill)
                    })
                })
            };
            let mut mask = ContentMask { bounds };
            mask.bounds.size.width *= fraction;
            let edge = mask.bounds.right();
            window.with_content_mask(Some(mask), |window| {
                window.paint_quad(fill(bounds, color).corner_radii(px(crate::radius::CONTROL)));
            });
            // Where the fill is still moving its edge breaks into dots.
            if fraction > 0. && fraction < 1. {
                const PITCH: f32 = 4.;
                let rows = (f32::from(bounds.size.height) / PITCH) as i32;
                for column in 0..3 {
                    let d = 2.2 - 0.6 * column as f32;
                    for row in 0..rows {
                        let stagger = if column % 2 == 0 { 0.5 } else { 0. };
                        let centre = point(
                            edge + px(2. + column as f32 * PITCH),
                            bounds.top() + px((row as f32 + 0.5 + stagger) * PITCH),
                        );
                        if centre.x >= bounds.right() || centre.y >= bounds.bottom() {
                            continue;
                        }
                        window.paint_quad(
                            fill(Bounds::centered_at(centre, size(px(d), px(d))), color)
                                .corner_radii(px(d / 2.)),
                        );
                    }
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::Fill;
    use std::time::{Duration, Instant};

    #[test]
    fn progress_stops_repainting_and_never_anticipates_bytes() {
        let start = Instant::now();
        let mut fill = Fill {
            fraction: 0.2,
            at: start,
        };
        assert!(!fill.advance(0.2, 400., start));
        for frame in 1..=24 {
            let before = fill.fraction;
            let moving = fill.advance(0.7, 400., start + Duration::from_millis(frame * 16));
            assert!((before..=0.7).contains(&fill.fraction));
            assert_eq!(moving, fill.fraction < 0.7);
            if frame == 1 {
                assert!(moving && fill.fraction > before);
            }
        }
        assert_eq!(fill.fraction, 0.7);
        assert!(!fill.advance(0.1, 400., start + Duration::from_secs(1)));
        assert_eq!(fill.fraction, 0.1);
    }
}
