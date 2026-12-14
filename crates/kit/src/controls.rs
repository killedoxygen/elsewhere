//! Things that are pressed, ticked or typed into.
use crate::{
    icons::{Icon, glyph},
    layout::{col, row},
    motion::{hover_fill, switch},
    text::{STRONG, label},
    theme::{Palette, metric},
};
use gpui::{prelude::*, *};

/// What floats above the window's content: menus, sheets, toasts and tooltips.
pub fn surface(p: Palette) -> Div {
    col()
        .bg(p.raised)
        .rounded(px(11.))
        .border_1()
        .border_color(p.line_strong)
        .shadow_lg()
        .occlude()
}

/// A quiet button: words that gain a fill under the pointer.
pub fn button(text: impl Into<SharedString>, p: Palette) -> Div {
    row()
        .flex_none()
        .h(px(26.))
        .rounded(px(6.))
        .px(px(9.))
        .justify_center()
        .text_size(px(12.))
        .relative()
        .child(hover_fill(Rgba { a: 0.085, ..p.ink }, 6.))
        .child(label(text))
}

/// The one button a prompt wants pressed.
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
        .relative()
        .child(hover_fill(
            Rgba {
                a: 0.15,
                ..p.surface
            },
            6.,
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
        .rounded(px(7.))
        .relative()
        .child(hover_fill(p.pill, 7.))
        .child(face)
}

/// The box beside anything that is on or off. `mixed` is on for some and off for others.
pub fn tick(selected: bool, mixed: bool, p: Palette) -> Div {
    // Keep the outside box and its hit target fixed. A newly mounted checkbox
    // starts in its actual state, including in recycled comparison rows.
    let mark = row()
        .size(px(16.))
        .justify_center()
        .rounded(px(5.))
        .border_1();
    row().size(px(16.)).flex_none().child(mark.with_spring(
        "check-fill",
        switch(selected),
        move |mut mark, t| {
            mark = mark.border_color(crate::mix(p.ink_4, p.ink, t));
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
        .rounded(px(5.))
        .bg(p.pill)
        .justify_center()
        .text_color(p.ink_2)
        .text_size(px(11.))
        .child(text.into())
}

/// The keys of a shortcut, as they are printed on this computer's keyboard: "Ctrl ⇧ N".
pub fn caps(keys: &str, p: Palette) -> Div {
    row()
        .flex_none()
        .gap(px(4.))
        .children(keys.split_whitespace().map(|key| {
            cap(
                if cfg!(target_os = "macos") && key == "Ctrl" {
                    "⌘"
                } else {
                    key
                },
                p,
            )
        }))
}

/// The box a text field sits in.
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
