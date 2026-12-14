//! Explain an icon or reveal a shortened name without making room for it.
use crate::{Layer, Palette, surface};
use gpui::{prelude::*, *};

pub fn hint(
    text: impl Into<SharedString>,
    p: Palette,
) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| Tip(text.clone(), p)).into()
}

struct Tip(SharedString, Palette);

impl Render for Tip {
    fn render(&mut self, w: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = self.1;
        let body = surface(p, Layer::Hint)
            .max_w((w.viewport_size().width - px(32.)).min(px(480.)))
            .font_family("Inter")
            .text_color(p.ink)
            .text_size(px(12.))
            .line_height(px(17.))
            .px(px(9.))
            .py(px(5.))
            .child(self.0.clone());
        // GPUI places the view one pixel from the pointer, flipping it above
        // near the lower edge. Leave room for the control in either direction.
        div()
            .py(px(12.))
            .child(crate::motion::Reveal::Hint.show("hint", body))
    }
}
