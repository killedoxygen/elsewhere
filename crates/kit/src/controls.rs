//! Things that are pressed, ticked or typed into.
use crate::{
    icons::{Icon, glyph},
    layout::row,
    motion::{hover_fill, switch},
    text::{STRONG, label},
    theme::{Palette, metric, radius},
};
use gpui::{prelude::*, *};

fn control_hover(p: Palette) -> impl IntoElement {
    hover_fill(Rgba { a: 0.085, ..p.ink }, radius::CONTROL)
}

/// A small folded folder with an inset symbol, shared by tabs and section headings.
pub fn folder_mark(icon: Icon, paper: Rgba, ink: Rgba) -> Div {
    div()
        .relative()
        .flex_none()
        .w(px(23.))
        .h(px(19.))
        .child(
            div()
                .absolute()
                .left(px(1.))
                .top_0()
                .w(px(10.))
                .h(px(7.))
                .rounded_t(px(3.))
                .bg(crate::mix(paper, ink, 0.24)),
        )
        .child(
            row()
                .absolute()
                .inset_0()
                .top(px(2.))
                .rounded(px(radius::MARK))
                .justify_center()
                .bg(paper)
                .child(glyph(icon, ink).size(px(19.))),
        )
}

/// A quiet button: words that gain a fill under the pointer.
pub fn button(text: impl Into<SharedString>, p: Palette) -> Div {
    row()
        .flex_none()
        .h(px(metric::CONTROL))
        .rounded(px(radius::CONTROL))
        .px(px(9.))
        .justify_center()
        .text_size(px(12.))
        .relative()
        .child(control_hover(p))
        .child(label(text))
}

/// Tint the actual surface beneath a secondary action, including on sheets.
pub fn secondary(text: impl Into<SharedString>, p: Palette) -> Div {
    button(text, p)
        .bg(Rgba { a: 0.07, ..p.ink })
        .font_weight(STRONG)
}

/// The one button a prompt wants pressed.
pub fn primary(text: impl Into<SharedString>, p: Palette) -> Div {
    row()
        .flex_none()
        .h(px(metric::CONTROL))
        .rounded(px(radius::CONTROL))
        .px(px(10.))
        .justify_center()
        .text_size(px(12.))
        .font_weight(STRONG)
        .bg(p.ink)
        .text_color(p.surface)
        .relative()
        .child(hover_fill(
            Rgba {
                a: 0.15,
                ..p.surface
            },
            radius::CONTROL,
        ))
        .child(label(text))
}

/// A square holding one glyph.
pub fn control(icon: Icon, p: Palette) -> Div {
    control_face(glyph(icon, p.ink_2), p)
}

/// The same hit target and hover treatment for a state-dependent glyph.
pub fn control_face(face: impl IntoElement, p: Palette) -> Div {
    row()
        .justify_center()
        .size(px(metric::CONTROL))
        .flex_none()
        .rounded(px(radius::CONTROL))
        .relative()
        .child(control_hover(p))
        .child(face)
}

/// The box beside anything that is on or off. `mixed` is on for some and off for others.
pub fn tick(selected: bool, mixed: bool, p: Palette) -> Div {
    // Keep the outside box and its hit target fixed. A newly mounted checkbox
    // starts in its actual state, including in recycled comparison rows.
    let mark = row()
        .size(px(16.))
        .justify_center()
        .rounded(px(radius::MARK))
        .border_1();
    row().size(px(16.)).flex_none().child(mark.with_spring(
        "check-fill",
        switch(selected),
        move |mut mark, t| {
            mark = mark.border_color(crate::mix(p.ink_3, p.ink, t));
            mark.bg(Rgba { a: t, ..p.ink }).when(t > 0., |s| {
                let mark = if mixed {
                    div().w(px(8.)).h(px(2.)).bg(p.surface)
                } else {
                    div()
                        .size(px(17.))
                        .child(glyph(Icon::Check, p.surface).size(px(17.)))
                };
                s.child(mark.flex_none().opacity(t))
            })
        },
    ))
}

/// A key, as it is printed on the keyboard.
pub fn cap(text: impl Into<SharedString>, p: Palette) -> Div {
    row()
        .px(px(5.))
        .h(px(18.))
        .min_w(px(18.))
        .rounded(px(radius::MARK))
        .bg(p.pill)
        .justify_center()
        .text_color(p.ink_2)
        .text_size(px(11.))
        .child(text.into())
}

/// A single, actionable key at the end of the connection field.
pub fn return_key(p: Palette) -> Div {
    row()
        .flex_none()
        .w(px(25.))
        .h(px(24.))
        .rounded(px(radius::KEY))
        .justify_center()
        .bg(Rgba { a: 0.07, ..p.ink })
        .hover(move |s| s.bg(Rgba { a: 0.13, ..p.ink }))
        .text_size(px(14.))
        .text_color(p.ink_2)
        .child("↵")
}

/// Menu shortcuts read as a single quiet label. Only real buttons get a fill.
pub fn caps(keys: &str, p: Palette) -> Div {
    row()
        .flex_none()
        .gap(px(6.))
        .text_color(p.ink_2)
        .text_size(px(11.5))
        .children(keys.split_whitespace().map(|key| {
            let key = if cfg!(target_os = "macos") && key == "Ctrl" {
                "⌘"
            } else {
                key
            };
            div().flex_none().child(key.to_owned())
        }))
}

/// Name an interactive element as a button for assistive technology.
pub trait ButtonLabel: StatefulInteractiveElement {
    fn button_label(self, label: impl Into<SharedString>) -> Self {
        self.role(Role::Button).aria_label(label)
    }
}

impl ButtonLabel for Stateful<Div> {}

/// Make an element answer a click by changing the view that drew it.
pub trait Tap {
    fn tap<V: 'static>(
        self,
        id: impl Into<ElementId>,
        cx: &Context<V>,
        f: impl Fn(&mut V) + 'static,
    ) -> Stateful<Div>;
}

impl Tap for Div {
    fn tap<V: 'static>(
        self,
        id: impl Into<ElementId>,
        cx: &Context<V>,
        f: impl Fn(&mut V) + 'static,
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
}
