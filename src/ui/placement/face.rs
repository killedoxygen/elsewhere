//! A single destination on a neutral sheet. Use the tab's ink and curvature,
//! with the same inset highlights as the other raised controls.
use super::*;
use kit::mix;

pub(super) fn paper(p: Palette) -> Rgba {
    mix(p.surface, p.well, 0.65)
}

pub(super) fn chip(p: Palette, scale: f32) -> Div {
    let edge = |y, blur, color: Rgba, a| {
        BoxShadow::new(px(0.), px(y), Rgba { a, ..color }.into()).blur_radius(px(blur))
    };
    let base = if p.dark {
        mix(p.pill, p.ink, 0.055)
    } else {
        p.surface
    };
    let white = rgb(0xffffff);
    let black = rgb(0);
    let ink = mix(base, p.ink, 0.90);
    let arm = || div().absolute().rounded_full().bg(ink);
    let span = px((18. * scale).round());
    let stroke = px(1.5);
    row()
        .relative()
        .flex_none()
        .justify_center()
        .w(px((52. * scale).round()))
        .h(px((36. * scale).round()))
        .rounded_full()
        .bg(linear_gradient(
            180.,
            linear_color_stop(mix(base, white, 0.055), 0.),
            linear_color_stop(mix(base, black, 0.045), 1.),
        ))
        .shadow(vec![
            edge(1., 0., white, 0.14).inset(),
            edge(-1., 0., black, 0.08).inset(),
            edge(1., 2., black, if p.dark { 0.24 } else { 0.12 }),
        ])
        .child(arm().w(span).h(stroke))
        .child(arm().w(stroke).h(span))
}
