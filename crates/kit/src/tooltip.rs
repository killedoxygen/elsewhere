//! Explain an icon or reveal a shortened name without making room for it.
use crate::{Layer, PLAIN, Palette, metric, motion::Reveal, surface};
use gpui::{prelude::*, *};
use std::{cell::Cell, rc::Rc};

pub trait Hint: Sized {
    fn hint(self, text: impl Into<SharedString>, p: Palette) -> Self {
        self.hint_at(text, p, Anchor::BottomCenter)
    }

    fn hint_at(self, text: impl Into<SharedString>, p: Palette, edge: Anchor) -> Self;
}

impl Hint for Stateful<Div> {
    fn hint_at(self, text: impl Into<SharedString>, p: Palette, edge: Anchor) -> Self {
        // GPUI handles the hover delay and dismissal. Measure the trigger without
        // taking layout space so the tip can sit on its centre line.
        let text = text.into();
        let target = Rc::new(Cell::default());
        let bounds = target.clone();
        self.child(
            canvas(move |area, _, _| bounds.set(area), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
        .tooltip(move |_, cx| {
            cx.new(|_| Tip {
                text: text.clone(),
                p,
                target: target.get(),
                edge,
            })
            .into()
        })
    }
}

struct Tip {
    text: SharedString,
    p: Palette,
    target: Bounds<Pixels>,
    edge: Anchor,
}

impl Render for Tip {
    fn render(&mut self, w: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let body = surface(self.p, Layer::Hint)
            .max_w((w.viewport_size().width - px(32.)).min(px(480.)))
            .font_family("Inter")
            .font_weight(PLAIN)
            .text_color(self.p.ink)
            .text_size(px(12.))
            .line_height(px(18.))
            .px(px(10.))
            .py(px((metric::CONTROL - 18.) / 2.))
            .child(self.text.clone());
        anchored()
            .attach(self.target.dilate(px(metric::INSET)), self.edge)
            .anchor(self.edge.opposite())
            .snap_to_window_with_margin(px(8.))
            .child(Reveal::Hint.show("hint", body))
    }
}
