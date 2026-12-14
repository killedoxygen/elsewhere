//! A folder with nothing to list says why in a sentence and offers one thing to do.
use super::{Host, Intent, Key, Look};
use crate::Folder;
use gpui::{prelude::*, *};
use kit::{STRONG, button, col, row};

/// The sentence, the quieter words that qualify it, and the one way out.
#[derive(Clone, Default)]
pub struct Empty {
    pub say: SharedString,
    pub qualify: SharedString,
    /// The button's words. Pressing it sends [`Intent::Mend`].
    pub mend: Option<SharedString>,
}

/// What the button under [`Empty::of`]'s sentence would do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mend {
    ClearFilter,
    ShowHidden,
}

impl Empty {
    /// The usual sentence for a folder as it stands.
    pub fn of(folder: &Folder) -> Self {
        let name = folder.path.leaf();
        if folder.loading {
            return Self {
                say: format!("Reading {name}.").into(),
                qualify: "The first names show as soon as they arrive.".into(),
                mend: None,
            };
        }
        match Self::mend_for(folder) {
            Some(Mend::ClearFilter) => Self {
                say: format!("Nothing in {name} has “{}” in its name.", folder.search).into(),
                qualify: "".into(),
                mend: Some("Show everything".into()),
            },
            Some(Mend::ShowHidden) => Self {
                say: format!("Everything in {name} is hidden.").into(),
                qualify: "".into(),
                mend: Some("Show hidden files".into()),
            },
            None => Self {
                say: format!("Nothing is in {name} yet.").into(),
                qualify: "Drop files here.".into(),
                mend: None,
            },
        }
    }

    /// What pressing the button of the usual sentence should do.
    pub fn mend_for(folder: &Folder) -> Option<Mend> {
        if folder.loading {
            None
        } else if !folder.search.is_empty() {
            Some(Mend::ClearFilter)
        } else if !folder.entries.is_empty() {
            Some(Mend::ShowHidden)
        } else {
            None
        }
    }
}

pub(super) fn draw<H: Host>(empty: Empty, key: Key, look: &Look, cx: &Context<H>) -> Stateful<Div> {
    let p = look.palette;
    let sentence = div().max_w(px(330.)).line_height(px(20.)).child(
        StyledText::new(format!("{} {}", empty.say, empty.qualify)).with_highlights([
            (
                0..empty.say.len(),
                HighlightStyle {
                    font_weight: Some(STRONG),
                    ..Default::default()
                },
            ),
            (
                empty.say.len()..empty.say.len() + 1 + empty.qualify.len(),
                HighlightStyle {
                    color: Some(Hsla::from(p.ink_3)),
                    ..Default::default()
                },
            ),
        ]),
    );
    let mut message = col()
        .items_start()
        .gap(px(10.))
        .pt(px(26.))
        .px(px(16.))
        .child(sentence);
    if let Some(mend) = empty.mend {
        message = message.child(
            row().child(
                button(mend, p)
                    .bg(p.pill)
                    .font_weight(STRONG)
                    .id(("mend", key))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |host, _, w, cx| {
                        cx.stop_propagation();
                        host.act(key, Intent::Mend, w, cx);
                        cx.notify()
                    })),
            ),
        );
    }
    let p = look.palette;
    message
        .opacity(look.opacity)
        .size_full()
        .id(("empty", key))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |host, _, w, cx| {
                host.act(key, Intent::Focus, w, cx);
                cx.notify()
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |host, e: &MouseDownEvent, w, cx| {
                host.act(key, Intent::Focus, w, cx);
                host.act(
                    key,
                    Intent::Menu {
                        row: None,
                        at: e.position,
                    },
                    w,
                    cx,
                );
                cx.notify()
            }),
        )
        .drag_over::<super::Dragged>(move |style, dragged, _, _| {
            if dragged.from != key {
                style.bg(p.selected_idle)
            } else {
                style
            }
        })
        .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(p.selected_idle))
        .on_drop(cx.listener(move |host, dragged: &super::Dragged, w, cx| {
            cx.stop_propagation();
            if dragged.from != key {
                host.act(
                    key,
                    Intent::Drop {
                        from: dragged.from,
                        generation: dragged.generation,
                        onto: None,
                    },
                    w,
                    cx,
                );
                cx.notify()
            }
        }))
        .on_drop(cx.listener(move |host, paths: &ExternalPaths, w, cx| {
            cx.stop_propagation();
            host.act(
                key,
                Intent::DropPaths {
                    paths: paths.paths().to_vec(),
                    onto: None,
                },
                w,
                cx,
            );
            cx.notify()
        }))
}
