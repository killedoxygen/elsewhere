//! The two boxes everything is laid out with, and the root that sets the type.
use crate::theme::Palette;
use gpui::{prelude::*, *};

pub fn row() -> Div {
    div().flex().flex_row().items_center().min_w_0()
}

pub fn col() -> Div {
    div().flex().flex_col().min_h_0().min_w_0()
}

/// The root of a window. Text inherits Inter, ink and line height from here.
pub fn base(p: Palette) -> Div {
    col()
        .relative()
        .size_full()
        .overflow_hidden()
        .bg(p.surface)
        .text_color(p.ink)
        .font_family("Inter")
        .font_weight(FontWeight(420.))
        .text_size(px(13.))
        .line_height(px(18.))
}
