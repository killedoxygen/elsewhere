//! Shared native controls. Text inherits Inter, ink and line height from the window.
use super::{
    Desktop,
    actions::Action,
    icons::{Icon, glyph},
    theme::{Palette, metric},
};
use gpui::{prelude::*, *};

mod progress;
pub use progress::progress_fill;

pub const STRONG: FontWeight = FontWeight(590.);
pub fn row() -> Div {
    div().flex().flex_row().items_center().min_w_0()
}
pub fn col() -> Div {
    div().flex().flex_col().min_h_0().min_w_0()
}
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
pub fn label(text: impl Into<SharedString>) -> Div {
    div().min_w_0().truncate().child(text.into())
}
pub fn detail(text: impl Into<SharedString>, color: Rgba) -> Div {
    label(text).text_size(px(12.)).text_color(color)
}
pub fn caption(text: impl Into<SharedString>, p: Palette) -> Div {
    label(text).text_size(px(11.5)).text_color(p.ink_3)
}
pub fn surface(p: Palette) -> Div {
    col()
        .bg(p.raised)
        .rounded(px(11.))
        .border_1()
        .border_color(p.line_strong)
        .shadow_lg()
        .occlude()
}
pub fn button(text: impl Into<SharedString>, p: Palette) -> Div {
    row()
        .flex_none()
        .h(px(26.))
        .rounded(px(6.))
        .px(px(9.))
        .justify_center()
        .text_size(px(12.))
        .hover(move |s| s.bg(p.pill))
        .child(label(text))
}
pub fn primary(text: impl Into<SharedString>, p: Palette) -> Div {
    row()
        .flex_none()
        .h(px(26.))
        .rounded(px(6.))
        .px(px(10.))
        .justify_center()
        .text_size(px(12.))
        .font_weight(STRONG)
        .bg(p.ink)
        .text_color(p.surface)
        .hover(|s| s.opacity(0.85))
        .child(label(text))
}
pub fn control(icon: Icon, p: Palette) -> Div {
    row()
        .justify_center()
        .size(px(metric::CONTROL))
        .flex_none()
        .rounded(px(7.))
        .hover(move |s| s.bg(p.pill))
        .child(glyph(icon, p.ink_2))
}
pub fn tick(selected: bool, mixed: bool, p: Palette) -> Div {
    row()
        .justify_center()
        .size(px(16.))
        .flex_none()
        .rounded(px(5.))
        .border_1()
        .border_color(if selected { p.ink } else { p.ink_4 })
        .when(selected, |s| s.bg(p.ink))
        .when(selected && !mixed, |s| {
            s.child(glyph(Icon::Check, p.surface).size(px(17.)))
        })
        .when(mixed, |s| s.child(div().w(px(8.)).h(px(2.)).bg(p.surface)))
}
pub fn cap(text: impl Into<SharedString>, p: Palette) -> Div {
    row()
        .px(px(5.))
        .h(px(18.))
        .min_w(px(18.))
        .rounded(px(5.))
        .bg(p.pill)
        .justify_center()
        .text_color(p.ink_2)
        .text_size(px(11.))
        .child(text.into())
}
pub fn field(p: Palette) -> Div {
    row()
        .flex_none()
        .h(px(34.))
        .rounded(px(8.))
        .bg(p.surface)
        .border_color(p.ink_4)
        .border_1()
        .px(px(10.))
}
pub trait Tap {
    fn tap(
        self,
        id: impl Into<ElementId>,
        cx: &Context<Desktop>,
        f: impl Fn(&mut Desktop) + 'static,
    ) -> Stateful<Div>;
    fn action(
        self,
        id: impl Into<ElementId>,
        cx: &Context<Desktop>,
        action: Action,
    ) -> Stateful<Div>;
}
impl Tap for Div {
    fn tap(
        self,
        id: impl Into<ElementId>,
        cx: &Context<Desktop>,
        f: impl Fn(&mut Desktop) + 'static,
    ) -> Stateful<Div> {
        self.id(id)
            .cursor_pointer()
            .active(|s| s.opacity(0.76))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                f(this);
                cx.notify();
            }))
    }
    fn action(
        self,
        id: impl Into<ElementId>,
        cx: &Context<Desktop>,
        action: Action,
    ) -> Stateful<Div> {
        self.tap(id, cx, move |this| this.app.apply(action.clone()))
    }
}

pub fn mark(p: Palette) -> Div {
    row()
        .relative()
        .size(px(18.))
        .flex_none()
        .child(glyph(Icon::MarkHere, p.ink).size(px(18.)))
        .child(
            glyph(Icon::MarkThere, p.accent_fill)
                .size(px(18.))
                .absolute()
                .left_0(),
        )
}

/// Explain an icon or reveal a truncated name without expanding the toolbar.
pub fn hint(
    text: impl Into<gpui::SharedString>,
    p: Palette,
) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| Tip(text.clone(), p)).into()
}

struct Tip(SharedString, Palette);

impl Render for Tip {
    fn render(&mut self, w: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = self.1;
        surface(p)
            .max_w((w.viewport_size().width - px(32.)).min(px(480.)))
            .font_family("Inter")
            .text_color(p.ink)
            .text_size(px(12.))
            .line_height(px(17.))
            .px(px(10.))
            .py(px(6.))
            .child(self.0.clone())
    }
}
