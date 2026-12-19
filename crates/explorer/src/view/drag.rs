//! A drag owns the files that were picked up. A background refresh can reorder
//! a listing before mouse-up, so neither the selection nor row indices travel.
#![cfg_attr(target_os = "linux", forbid(unsafe_code))]
use super::{Host, Intent, Key, Look};
use crate::{Folder, Kind, Location};
use gpui::{prelude::*, *};
use kit::{Icon, PLAIN, Palette, glyph, label, measure, surface};
use std::{
    cell::{Cell, OnceCell, RefCell},
    path::PathBuf,
    pin::Pin,
};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "linux")]
pub(super) mod x11;

#[derive(Clone, Debug, PartialEq, Eq)]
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
    Path(Location),
}

// A move is always explicit, including when a second modifier is held or
// a different application supplied the paths. Native drags offer copies.
fn move_requested(modifiers: Modifiers) -> bool {
    modifiers == Modifiers::shift()
}

/// Resolve a selection only once the pointer moves far enough to start a drag.
/// A column beside the main listing can also supply a single file of its own.
pub(super) enum Pickup {
    Selection(usize),
    Single(Location, Kind),
}

impl Pickup {
    // A branch of a tree or an adjacent column can be dragged back into
    // the same pane's main folder. Ordinary rows are already there.
    fn outside_root(&self, folder: &Folder) -> bool {
        matches!(self, Self::Single(..))
            || (folder.mode() == crate::folder::Mode::Tree
                && folder.selected_roots().any(|row| folder.depth(row) > 0))
    }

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

/// Requesting paths on hover is common. Keep the temporary directory
/// only if the user goes on to drop the files.
pub struct DownloadedFiles {
    pub paths: Vec<PathBuf>,
    pub keep: Box<dyn FnOnce() + Send>,
}

pub type DragDownload = Pin<Box<dyn Future<Output = Option<DownloadedFiles>> + Send>>;

struct ReadyFiles {
    paths: FileDragPaths,
    keep: Option<Box<dyn FnOnce() + Send>>,
}

pub enum RemoteDrag {
    Paths(Vec<PathBuf>),
    Download(DragDownload),
}

enum Outgoing {
    Ready(FileDragPaths),
    Remote(DragDownload, Vec<bool>),
}

impl Outgoing {
    async fn resolve(self) -> Option<ReadyFiles> {
        match self {
            Self::Ready(paths) => Some(ReadyFiles { paths, keep: None }),
            Self::Remote(download, folders) => {
                let DownloadedFiles { paths, keep } = download.await?;
                if paths.len() != folders.len() || paths.iter().any(|p| !p.is_absolute()) {
                    return None;
                }
                Some(ReadyFiles {
                    paths: FileDragPaths::new(paths.into_iter().zip(folders)),
                    keep: Some(keep),
                })
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn uris(paths: FileDragPaths) -> anyhow::Result<String> {
    let mut uris = String::new();
    for (path, _) in paths.entries() {
        let url =
            url::Url::from_file_path(path).map_err(|_| anyhow::anyhow!("Invalid file path"))?;
        uris.push_str(url.as_str());
        uris.push_str("\r\n");
    }
    Ok(uris)
}

struct Dragged {
    owner: EntityId,
    from: Key,
    outside_root: Cell<bool>,
    files: RefCell<Option<Dropped>>,
    preview: OnceCell<Entity<DragLabel>>,
    #[cfg(target_os = "linux")]
    source: RefCell<Option<x11::Source>>,
    #[cfg(any(windows, target_os = "macos"))]
    scheduled: RefCell<Option<Task<()>>>,
}

impl Dragged {
    fn new(owner: EntityId, from: Key) -> Self {
        Self {
            owner,
            from,
            outside_root: Cell::new(false),
            files: RefCell::default(),
            preview: OnceCell::new(),
            #[cfg(target_os = "linux")]
            source: RefCell::default(),
            #[cfg(any(windows, target_os = "macos"))]
            scheduled: RefCell::default(),
        }
    }

    // Borrow the pickup. GPUI may restore the very same drag if the pointer
    // comes back into this window, where the original rows still matter.
    fn paths<H: Host>(&self, host: &mut H) -> Option<Outgoing> {
        let files = self.files.borrow();
        let Dropped::Rows { root, items, .. } = files.as_ref()? else {
            return None;
        };
        if items.is_empty() || host.folder(self.from)?.path != *root {
            return None;
        }
        match root {
            Location::Local(_) => {
                let paths = items
                    .iter()
                    .map(|(at, kind)| match at {
                        Location::Local(path) if path.is_absolute() => {
                            Some((path.clone(), *kind == Kind::Folder))
                        }
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()?;
                Some(Outgoing::Ready(FileDragPaths::new(paths)))
            }
            Location::Remote(_) => {
                let folders = items.iter().map(|(_, kind)| *kind == Kind::Folder);
                match host.remote_drag_paths(self.from, items)? {
                    RemoteDrag::Paths(paths)
                        if paths.len() == items.len() && paths.iter().all(|p| p.is_absolute()) =>
                    {
                        Some(Outgoing::Ready(FileDragPaths::new(
                            paths.into_iter().zip(folders),
                        )))
                    }
                    RemoteDrag::Paths(_) => None,
                    RemoteDrag::Download(download) => {
                        Some(Outgoing::Remote(download, folders.collect()))
                    }
                }
            }
        }
    }

    // Windows and AppKit need local paths at the start of the system drag.
    // Keep the task on this gesture so returning or releasing cancels it.
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    fn motion<H: Host>(&self, host: &mut H, w: &mut Window, cx: &mut Context<H>) {
        #[cfg(target_os = "linux")]
        if cx.compositor_name() != "X11" {
            return;
        }
        if inside(w, w.mouse_position()) {
            #[cfg(target_os = "linux")]
            self.source.take();
            #[cfg(any(windows, target_os = "macos"))]
            self.scheduled.take();
            return;
        }
        #[cfg(target_os = "linux")]
        if let Some(source) = self.source.borrow().as_ref() {
            source.moved(w);
            return;
        }
        #[cfg(any(windows, target_os = "macos"))]
        if self.scheduled.borrow().is_some() {
            return;
        }
        #[cfg(target_os = "macos")]
        if !matches!(
            &*self.files.borrow(),
            Some(Dropped::Rows {
                root: Location::Remote(_),
                ..
            })
        ) {
            return;
        }
        let paths = self.paths(host);
        cx.notify();
        #[cfg(target_os = "linux")]
        self.source.replace(Some(x11::Source::start(
            paths,
            w,
            &host.state(self.from).outgoing,
            host.drag_report(),
        )));
        #[cfg(target_os = "macos")]
        if let Some(paths) = paths {
            self.scheduled.replace(macos::start(paths, w, cx));
        }
        #[cfg(windows)]
        if let Some(paths) = paths {
            self.scheduled.replace(Some(windows::start(paths, w, cx)));
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn inside(w: &Window, at: Point<Pixels>) -> bool {
    Bounds::new(Point::default(), w.viewport_size()).contains(&at)
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
pub(super) fn track<H: Host>(area: Stateful<Div>, key: Key, cx: &Context<H>) -> Stateful<Div> {
    let area = area.on_drag_move(cx.listener(move |host, e: &DragMoveEvent<Dragged>, w, cx| {
        let Some(drag) = e.dragged_item().downcast_ref::<Dragged>() else {
            return;
        };
        if drag.from == key && drag.owner == cx.entity_id() && e.event.dragging() {
            drag.motion(host, w, cx);
        }
    }));
    #[cfg(target_os = "linux")]
    let area = area.on_mouse_up_out(
        MouseButton::Left,
        cx.listener(move |host, e: &MouseUpEvent, w, _| {
            if !inside(w, e.position) {
                host.state(key).outgoing.finish(w);
            }
        }),
    );
    area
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
    let exporter = entity.clone();
    let palette = look.palette;
    line.on_drag(
        Dragged::new(cx.entity_id(), key),
        move |dragged, offset, w, cx| {
            let payload = entity
                .update(cx, |host, _cx| {
                    let folder = host.folder(key)?;
                    let items = pickup.items(folder);
                    let name = match items.as_slice() {
                        [] => return None,
                        [(file, _)] => file.leaf(),
                        _ => format!("{} items", items.len()),
                    };
                    dragged.outside_root.set(pickup.outside_root(folder));
                    dragged.files.replace(Some(Dropped::Rows {
                        from: key,
                        root: folder.path.clone(),
                        items,
                    }));
                    // A fast first motion can cross the edge before a drag-move event.
                    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
                    if !inside(w, w.mouse_position()) {
                        dragged.motion(host, w, _cx);
                    }
                    Some(name)
                })
                .ok()
                .flatten();
            let preview =
                cx.new(|_| drag_label(payload.unwrap_or_default(), Icon::Copy, offset, palette));
            let _ = dragged.preview.set(preview.clone());
            preview
        },
    )
    .external_drag_payload(move |drag: &Dragged, _w, cx| {
        #[cfg(any(windows, target_os = "macos"))]
        if drag.scheduled.borrow().is_some() {
            return None;
        }
        exporter
            .update(cx, |host, cx| {
                let paths = drag.paths(host);
                cx.notify();
                match paths? {
                    Outgoing::Ready(paths) => Some(ExternalDragPayload::Files(paths)),
                    Outgoing::Remote(..) => None,
                }
            })
            .ok()
            .flatten()
    })
}

/// A subfolder must stand out from both the surrounding pane and its
/// selected files. An inset stroke keeps the icon and text exactly in place.
pub(super) fn subfolder(p: Palette) -> impl Fn(StyleRefinement) -> StyleRefinement + Copy {
    move |style| kit::ring(style.bg(p.selected), p.accent)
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
    let accepts = move |drag: &Dragged| {
        drag.owner == owner && (drag.from != key || !folder || drag.outside_root.get())
    };
    let host = cx.weak_entity();
    let hover = onto.clone();
    let external = onto.clone();
    // Capture visits the pane before its children, so the innermost matching
    // folder supplies the label. The pointer position expires stale labels.
    area.on_drag_move(move |e: &DragMoveEvent<Dragged>, _, cx| {
        let drag = e.drag(cx);
        if e.bounds.contains(&e.event.position)
            && accepts(drag)
            && let Some(view) = drag.preview.get().cloned()
            && let Ok(target) = host.read_with(cx, |host, _| host.drop_name(key, &hover, drag.from))
        {
            view.update(cx, |preview, _| {
                preview.target = target.map(|name| (e.event.position, name));
            });
        }
    })
    .drag_over::<Dragged>(move |style, drag, _, _| {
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
                    moving: move_requested(w.modifiers()),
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
                moving: false,
            },
            w,
            cx,
        );
        cx.notify();
    }))
}

/// A label that follows a drag, independent of where the row was grabbed.
pub fn drag_label(text: String, icon: Icon, offset: Point<Pixels>, palette: Palette) -> DragLabel {
    DragLabel {
        text: text.into(),
        icon,
        target: None,
        offset,
        palette,
    }
}

pub struct DragLabel {
    text: SharedString,
    icon: Icon,
    target: Option<(Point<Pixels>, String)>,
    offset: Point<Pixels>,
    palette: Palette,
}

impl Render for DragLabel {
    fn render(&mut self, w: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // GPUI anchors a drag to the origin of the entire grabbed row. Cancel
        // that offset so even a grab on the date column follows the pointer.
        let mouse = w.mouse_position();
        let size = w.viewport_size();
        let p = self.palette;
        let (icon, color, text) = match &self.target {
            Some((at, name)) if *at == mouse && move_requested(w.modifiers()) => {
                (Icon::ArrowRight, p.accent, format!("Move to {name}").into())
            }
            Some((at, name)) if *at == mouse => {
                (Icon::Copy, p.ink_2, format!("Copy to {name}").into())
            }
            _ => (self.icon, p.ink_2, self.text.clone()),
        };
        let width = (measure(w.text_system(), &text, 13., PLAIN).ceil() + 46.).min(280.);
        let x = if mouse.x + px(width + 14.) > size.width {
            px(-width - 12.).max(px(4.) - mouse.x)
        } else {
            px(12.)
        };
        let y = if mouse.y + px(44.) > size.height {
            -40.
        } else {
            12.
        };
        let body = surface(p, kit::Layer::Drag)
            .flex_row()
            .items_center()
            .gap(px(5.))
            .w(px(width))
            .h(px(30.))
            .font_family("Inter")
            .font_weight(PLAIN)
            .text_color(p.ink)
            .text_size(px(13.))
            .px(px(9.))
            .child(glyph(icon, color).size(px(18.)).flex_none())
            .child(label(text));
        div().child(
            div()
                .relative()
                .left(self.offset.x + x)
                .top(self.offset.y + px(y))
                .child(kit::motion::Reveal::Hint.show("drag-label", body)),
        )
    }
}

#[cfg(test)]
mod tests;
