//! The one texture: a corner of dots that thin out as they leave it.
use gpui::{prelude::*, *};

/// Dots filling a bottom corner of whatever this is put in, fading towards the middle.
/// `reach` is how far from the corner they run, in points; `left` picks the left corner.
pub fn halftone_corner(color: Rgba, reach: f32, left: bool) -> impl IntoElement {
    const PITCH: f32 = 7.;
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let corner = if left {
                bounds.bottom_left()
            } else {
                bounds.bottom_right()
            };
            let across = if left { 1. } else { -1. };
            let steps = (reach / PITCH) as i32;
            for i in 0..steps {
                for j in 0..steps {
                    // Every other row is set half a step across, as a printed screen is.
                    let x = (i as f32 + if j % 2 == 0 { 0.5 } else { 0. }) * PITCH;
                    let y = (j as f32 + 0.5) * PITCH;
                    let far = (x.hypot(y) / reach).min(1.);
                    let d = 3.2 * (1. - far).powf(1.35);
                    if d < 0.5 {
                        continue;
                    }
                    let centre = point(corner.x + px(across * x), corner.y - px(y));
                    if !bounds.contains(&centre) {
                        continue;
                    }
                    let dot = Bounds::centered_at(centre, size(px(d), px(d)));
                    window.paint_quad(
                        fill(
                            dot,
                            Rgba {
                                a: 0.5 * (1. - far),
                                ..color
                            },
                        )
                        .corner_radii(px(d / 2.)),
                    );
                }
            }
        },
    )
    .absolute()
    .inset_0()
}
