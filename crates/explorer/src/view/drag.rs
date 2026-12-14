//! A drag owns the files that were picked up. A background refresh can reorder
//! a listing before mouse-up, so neither the selection nor row indices travel.
use super::{Host, Intent, Key, Look};
use crate::{Folder, Kind, Location};
use gpui::{prelude::*, *};
use kit::{Icon, PLAIN, Palette, glyph, label, measure, surface};
use std::{cell::Cell, path::PathBuf};

#[derive(Clone, Debug)]
pub enum Dropped {
    Rows {
        from: Key,
        root: Location,
        items: Vec<(Location, Kind)>,
    },
    External(Vec<PathBuf>),
}

#[derive(Clone, Debug)]
pub enum Destination {
    Folder,
    Row(usize),
    Column(Location),
}

/// Resolve a selection only once the pointer moves far enough to start a drag.
/// A column beside the main listing can also supply a single file of its own.
pub(super) enum Pickup {
    Selection(usize),
    Single(Location, Kind),
}

impl Pickup {
    fn items(&self, folder: &Folder) -> Vec<(Location, Kind)> {
        match self {
            Self::Single(at, kind) => vec![(at.clone(), *kind)],
            Self::Selection(row) if folder.selected.contains(row) => folder
                .selected_roots()
                .map(|i| (folder.location(i), folder.at(i).kind))
                .collect(),
            _ => Vec::new(),
        }
    }
}

struct Dragged {
    owner: EntityId,
    from: Key,
    files: Cell<Option<Dropped>>,
}

pub(super) fn draggable<H: Host>(
    line: Stateful<Div>,
    key: Key,
    pickup: Pickup,
    look: &Look,
    cx: &Context<H>,
) -> Stateful<Div> {
    if look.stale {
        return line;
    }
    let entity = cx.weak_entity();
    let palette = look.palette;
    line.on_drag(
        Dragged {
            owner: cx.entity_id(),
            from: key,
            files: Cell::new(None),
        },
        move |dragged, offset, w, cx| {
            let payload = entity
                .read_with(cx, |host, _| {
                    let folder = host.folder(key)?;
                    let items = pickup.items(folder);
                    let name = match items.as_slice() {
                        [] => return None,
                        [(file, _)] => file.leaf(),
                        _ => format!("{} items", items.len()),
                    };
                    dragged.files.set(Some(Dropped::Rows {
                        from: key,
                        root: folder.path.clone(),
                        items,
                    }));
                    Some(name)
                })
                .ok()
                .flatten();
            let text = payload.unwrap_or_default();
            let width = (measure(w.text_system(), &text, 13., PLAIN).ceil() + 46.).min(240.);
            cx.new(|_| Preview {
                text: text.into(),
                width,
                offset,
                palette,
            })
        },
    )
}

/// A subfolder must stand out from both the surrounding pane and its
/// selected files. An inset stroke keeps the icon and text exactly in place.
pub(super) fn subfolder(p: Palette) -> impl Fn(StyleRefinement) -> StyleRefinement + Copy {
    let edge = kit::mix(p.surface, p.accent, 0.68);
    let fill = kit::mix(p.surface, p.accent_fill, 0.19);
    move |style| {
        style.bg(fill).shadow(vec![
            BoxShadow::new(px(0.), px(0.), edge.into())
                .spread_radius(px(1.))
                .inset(),
        ])
    }
}

/// All drop zones use the same dispatch, including empty folders and tabs.
/// GPUI delivers the drop to the innermost matching element.
pub fn receive<H: Host, E: InteractiveElement>(
    area: E,
    key: Key,
    onto: Destination,
    highlight: impl Fn(StyleRefinement) -> StyleRefinement + Copy + 'static,
    cx: &Context<H>,
) -> E {
    let owner = cx.entity_id();
    let folder = matches!(onto, Destination::Folder);
    let accepts = move |drag: &Dragged| drag.owner == owner && (drag.from != key || !folder);
    let external = onto.clone();
    area.drag_over::<Dragged>(move |style, drag, _, _| {
        if accepts(drag) {
            highlight(style)
        } else {
            style
        }
    })
    .drag_over::<ExternalPaths>(move |style, _, _, _| highlight(style))
    .on_drop(cx.listener(move |host, drag: &Dragged, w, cx| {
        if accepts(drag)
            && let Some(files) = drag.files.take()
        {
            host.act(
                key,
                Intent::Drop {
                    files,
                    onto: onto.clone(),
                },
                w,
                cx,
            );
            cx.notify();
        }
    }))
    .on_drop(cx.listener(move |host, paths: &ExternalPaths, w, cx| {
        let files = Dropped::External(paths.paths().to_vec());
        host.act(
            key,
            Intent::Drop {
                files,
                onto: external.clone(),
            },
            w,
            cx,
        );
        cx.notify();
    }))
}

struct Preview {
    text: SharedString,
    width: f32,
    offset: Point<Pixels>,
    palette: Palette,
}

impl Render for Preview {
    fn render(&mut self, w: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // GPUI anchors a drag to the origin of the entire grabbed row. Cancel
        // that offset so even a grab on the date column follows the pointer.
        let mouse = w.mouse_position();
        let size = w.viewport_size();
        let x = if mouse.x + px(self.width + 14.) > size.width {
            px(-self.width - 12.).max(px(4.) - mouse.x)
        } else {
            px(12.)
        };
        let y = if mouse.y + px(44.) > size.height {
            -40.
        } else {
            12.
        };
        let p = self.palette;
        let body = surface(p)
            .flex_row()
            .items_center()
            .gap(px(5.))
            .w(px(self.width))
            .h(px(30.))
            .rounded(px(8.))
            .font_family("Inter")
            .font_weight(PLAIN)
            .text_color(p.ink)
            .text_size(px(13.))
            .px(px(9.))
            .child(glyph(Icon::Copy, p.ink_2).size(px(18.)).flex_none())
            .child(label(self.text.clone()));
        div().child(
            div()
                .relative()
                .left(self.offset.x + x)
                .top(self.offset.y + px(y))
                .child(kit::motion::Reveal::Hint.show("drag-label", body)),
        )
    }
}
