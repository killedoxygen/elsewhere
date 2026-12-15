//! Shared surface, field and focus treatments. Inset shadows never consume
//! layout space, so keyboard focus doesn't move text or change a hit area.
use crate::{Palette, col, metric, mix, radius, row};
use gpui::{prelude::*, *};

#[derive(Clone, Copy)]
pub enum Layer {
    Popover,
    Sheet,
    Hint,
    Drag,
}

fn shadow(y: f32, blur: f32, color: Rgba, a: f32) -> BoxShadow {
    BoxShadow::new(px(0.), px(y), Rgba { a, ..color }.into()).blur_radius(px(blur))
}

/// A raised button seated in a shallow surround tinted with the primary ink.
pub fn floating_button(p: Palette, face: impl IntoElement, right_accent: Option<Rgba>) -> Div {
    let rim = |weight| mix(p.raised, p.ink, weight);
    let (top, bottom) = if p.dark {
        (rim(0.33), rim(0.16))
    } else {
        (rim(0.18), rim(0.31))
    };
    row()
        .group("floating")
        .relative()
        .size(px(metric::CONTROL))
        .flex_none()
        .p(px(3.))
        .rounded_full()
        .justify_center()
        .bg(linear_gradient(
            180.,
            linear_color_stop(top, 0.),
            linear_color_stop(bottom, 1.),
        ))
        .shadow(vec![
            shadow(1., 0., p.ink, 0.14).inset(),
            shadow(1., 2., rgb(0), if p.dark { 0.24 } else { 0.10 }),
            shadow(3., 8., rgb(0), if p.dark { 0.18 } else { 0.07 }),
        ])
        // Keep the tint under the raised face so it follows the existing rim.
        .when_some(right_accent, |s, color| {
            let tint = linear_gradient(
                90.,
                linear_color_stop(Rgba { a: 0., ..color }, 0.68),
                linear_color_stop(color, 0.97),
            );
            s.child(div().absolute().inset_0().rounded_full().bg(tint))
        })
        .child(
            row()
                .size_full()
                .rounded_full()
                .justify_center()
                .bg(mix(p.raised, p.pill, 0.35))
                .shadow(vec![
                    shadow(1., 0., rgb(0xffffff), 0.11).inset(),
                    shadow(-1., 0., rgb(0), 0.08).inset(),
                    shadow(1., 2., rgb(0), if p.dark { 0.28 } else { 0.15 }),
                ])
                .group_hover("floating", move |s| s.bg(p.raised_hover))
                .child(face),
        )
}

/// Raised elements share a faint top edge. Only larger surfaces need
/// a second, wider shadow to separate them from the workspace.
pub fn surface(p: Palette, layer: Layer) -> Div {
    let (shade, near, far) = if p.dark {
        (rgb(0), 0.22, 0.36)
    } else {
        (rgb(0x31231f), 0.07, 0.12)
    };
    let rim = shadow(1., 0., p.ink, 0.09).inset();
    let small = shadow(3., 9., shade, near);
    let (corner, shadows) = match layer {
        Layer::Hint => (radius::HINT, vec![rim, small]),
        Layer::Drag => (radius::FIELD, vec![rim, small]),
        Layer::Popover => (
            radius::POPOVER,
            vec![
                rim,
                shadow(2., 4., shade, near).spread_radius(px(-1.)),
                shadow(10., 24., shade, far).spread_radius(px(-6.)),
            ],
        ),
        Layer::Sheet => (
            radius::SHEET,
            vec![
                rim,
                small,
                shadow(16., 40., shade, far).spread_radius(px(-6.)),
            ],
        ),
    };
    col()
        .bg(p.raised)
        .rounded(px(corner))
        .shadow(shadows)
        .occlude()
}

pub fn ring<S: Styled>(frame: S, color: Rgba) -> S {
    frame.shadow(vec![
        shadow(0., 0., color, 1.).spread_radius(px(2.)).inset(),
    ])
}

fn recessed(p: Palette, fill: Rgba) -> Div {
    let (top, bottom) = if p.dark {
        (shadow(1., 2., rgb(0), 0.20), shadow(-1., 0., p.ink, 0.055))
    } else {
        (shadow(1., 2., p.ink, 0.06), shadow(-1., 0., p.ink, 0.02))
    };
    row()
        .flex_none()
        .bg(fill)
        .shadow(vec![top.inset(), bottom.inset()])
        .hover(move |s| s.bg(mix(fill, p.ink, 0.025)))
}

pub fn field(p: Palette) -> Div {
    recessed(p, p.field)
        .h(px(metric::FIELD))
        .rounded(px(radius::FIELD))
        .px(px(11.))
}

/// The larger address field sits directly on the pane, including in a split.
pub fn address(p: Palette) -> Div {
    recessed(p, p.well)
        .h(px(metric::ADDRESS))
        .rounded(px(radius::POPOVER))
        .pl(px(12.))
        .pr(px(9.))
        .gap(px(8.))
}

#[cfg(test)]
mod tests {
    use super::{Palette, address, field, ring};
    use gpui::Styled;

    #[test]
    fn focus_and_validation_leave_field_geometry_intact() {
        for dark in [true, false] {
            let p = Palette::of(dark);
            for build in [field, address] {
                let mut idle = build(p).style().clone();
                idle.box_shadow = None;
                for color in [p.focus, p.danger] {
                    let mut active = ring(build(p), color).style().clone();
                    let shadows = active.box_shadow.take().unwrap();
                    assert!(shadows.iter().any(|shadow| shadow.inset));
                    assert_eq!(active, idle);
                }
            }
        }
    }
}
