//! Things that are pressed, ticked or typed into.
use crate::{
    icons::{Icon, glyph},
    layout::{col, row},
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
        .hover(move |s| s.bg(p.pill))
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
        .hover(|s| s.opacity(0.85))
        .child(label(text))
}

/// A square holding one glyph.
pub fn control(icon: Icon, p: Palette) -> Div {
    row()
        .justify_center()
        .size(px(metric::CONTROL))
        .flex_none()
        .rounded(px(7.))
        .hover(move |s| s.bg(p.pill))
        .child(glyph(icon, p.ink_2))
}

/// The box beside anything that is on or off. `mixed` is on for some and off for others.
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
