//! The corner takes shape once as a new connection page opens. The dots
//! stay registered to the corner throughout the following connection steps.
use crate::motion::settle;
use gpui::{prelude::*, *};
use std::{sync::LazyLock, time::Duration};

struct Dot {
    x: f32,
    y: f32,
    diameter: f32,
    alpha: f32,
    delay: f32,
}

/// Keep the pattern anchored to the bottom right at every scale.
/// Compute the density falloff just once, including for the final still frame.
static DOTS: LazyLock<Vec<Dot>> = LazyLock::new(|| {
    const PITCH: f32 = 7.;
    const REACH: f32 = 300.;
    let steps = (REACH / PITCH) as i32;
    let mut dots = Vec::new();
    for i in 0..steps {
        for j in 0..steps {
            let x = (i as f32 + if j % 2 == 0 { 0.5 } else { 0. }) * PITCH;
            let y = (j as f32 + 0.5) * PITCH;
            let far = (x.hypot(y) / REACH).min(1.);
            let near = 1. - far;
            let alpha = 0.6 * near.powf(1.5);
            if alpha >= 0.03 {
                dots.push(Dot {
                    x,
                    y,
                    diameter: (1. + 2.2 * near.powf(1.6)).round(),
                    alpha,
                    delay: far * 0.62,
                });
            }
        }
    }
    dots
});

pub fn halftone_corner(id: impl Into<ElementId>, color: Rgba, room: f32) -> impl IntoElement {
    div().absolute().inset_0().with_animation(
        id,
        Animation::new(Duration::from_millis(380)),
        move |area, phase| {
            area.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let corner = bounds.bottom_right();
                        for dot in DOTS.iter() {
                            if phase <= dot.delay || dot.x >= room {
                                continue;
                            }
                            // The pattern should disappear before the first
                            // text column, even while resizing a narrow pane.
                            let fade = ((room - dot.x) / 100.).clamp(0., 1.);
                            let x = -dot.x;
                            let origin =
                                point((corner.x + px(x)).floor(), (corner.y - px(dot.y)).floor());
                            if !bounds.contains(&origin) {
                                continue;
                            }
                            let d = px(dot.diameter);
                            let a = dot.alpha * fade * settle((phase - dot.delay) / 0.46);
                            let bounds = Bounds::new(origin, size(d, d));
                            window
                                .paint_quad(fill(bounds, Rgba { a, ..color }).corner_radii(d / 2.));
                        }
                    },
                )
                .size_full(),
            )
        },
    )
}

#[cfg(test)]
mod tests {
    use super::DOTS;

    #[test]
    fn final_frame_prints_the_whole_corner() {
        assert!(!DOTS.is_empty());
        for dot in DOTS.iter() {
            assert!(dot.delay + 0.46 <= 1.);
        }
    }
}
