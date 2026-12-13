//! Text in the three sizes the interface uses, and its measured width.
use crate::theme::Palette;
use gpui::{prelude::*, *};

pub const STRONG: FontWeight = FontWeight(590.);
pub const PLAIN: FontWeight = FontWeight(420.);

/// Text that gives way: it shortens with an ellipsis when its box is too narrow.
pub fn label(text: impl Into<SharedString>) -> Div {
    div().min_w_0().truncate().child(text.into())
}

pub fn detail(text: impl Into<SharedString>, color: Rgba) -> Div {
    label(text).text_size(px(12.)).text_color(color)
}

pub fn caption(text: impl Into<SharedString>, p: Palette) -> Div {
    label(text).text_size(px(11.5)).text_color(p.ink_3)
}

/// Text that keeps its measured width: it neither wraps nor shortens itself.
pub fn word(text: impl Into<SharedString>) -> Div {
    div().flex_none().whitespace_nowrap().child(text.into())
}

/// The width `text` takes in Inter at `size`, so a layout can be decided before it is drawn.
pub fn measure(system: &WindowTextSystem, text: &str, size: f32, weight: FontWeight) -> f32 {
    if text.is_empty() {
        return 0.;
    }
    let run = TextRun {
        len: text.len(),
        font: Font {
            family: "Inter".into(),
            weight,
            ..Default::default()
        },
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    system
        .layout_line(text, px(size), &[run], None)
        .width
        .into()
}
