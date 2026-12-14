//! What follows the pointer while rows are dragged.
use super::Key;
use gpui::{prelude::*, *};
use kit::{Palette, surface};

/// Rows picked up from a folder. A host learns of the drop as an
/// [`Intent::Drop`](super::Intent::Drop).
#[derive(Clone)]
pub struct Dragged {
    pub from: Key,
    /// The listing the rows were picked up from. A drop on a later one is ignored.
    pub generation: u64,
    pub(super) label: SharedString,
    pub(super) palette: Palette,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let body = surface(self.palette)
            .text_color(self.palette.ink)
            .font_family("Inter")
            .text_size(px(13.))
            .px(px(10.))
            .py(px(4.))
            .child(self.label.clone());
        kit::motion::Reveal::Hint.show("drag-label", body)
    }
}
