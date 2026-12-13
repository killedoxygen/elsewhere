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
                    let near = 1. - far;
                    // Dots are whole pixels wide and sit on whole pixels: anything finer
                    // comes out uneven. Far ones thin out by fading instead.
                    let d = (1. + 2.2 * near.powf(1.6)).round();
                    let alpha = 0.6 * near.powf(1.5);
                    if alpha < 0.03 {
                        continue;
                    }
                    let centre = point(
                        (corner.x + px(across * x)).floor(),
                        (corner.y - px(y)).floor(),
                    );
                    if !bounds.contains(&centre) {
                        continue;
                    }
                    let dot = Bounds::new(centre, size(px(d), px(d)));
                    window
                        .paint_quad(fill(dot, Rgba { a: alpha, ..color }).corner_radii(px(d / 2.)));
                }
            }
        },
    )
    .absolute()
    .inset_0()
}
