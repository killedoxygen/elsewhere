//! The views that draw a [`Folder`].
//!
//! A host is the GPUI view that owns the folders. It implements [`Host`]: it lends a
//! folder by key, says how it should look this frame, and is told what the user meant as
//! an [`Intent`]. The views never change a folder themselves; [`apply`] makes the usual
//! change for the intents that have one, so a host only writes what is its own.
//!
//! ```ignore
//! impl explorer::view::Host for Window {
//!     fn folder(&self, key: Key) -> Option<&Folder> { self.folders.get(&key) }
//!     fn look(&self, key: Key) -> Look { Look::plain(self.palette, 480.) }
//!     fn state(&self, key: Key) -> &State { &self.states[&key] }
//!     fn act(&mut self, key: Key, intent: Intent, _: &mut gpui::Window, cx: &mut Context<Self>) {
//!         if let Some(folder) = self.folders.get_mut(&key) {
//!             explorer::view::apply(folder, &intent);
//!         }
//!         cx.notify()
//!     }
//! }
//! // In render:
//! col().child(explorer::view::headings(self, key, cx))
//!      .child(explorer::view::folder(self, key, cx))
//! ```
mod widths;
pub use widths::{Edge, Resize, Widths};
mod columns;
mod drag;
mod empty;
mod grid;
mod headings;
mod keys;
mod lines;
mod list;
mod object;
mod row;

pub use drag::Dragged;
pub use empty::{Empty, Mend};
pub use headings::headings;
pub use headings::summary;
pub use keys::key;
pub use lines::Lines;
pub use object::object_for;
pub use row::listed;

use crate::{
    Entry, Folder, Location,
    folder::{Column, Mode},
};
use gpui::{prelude::*, *};
use kit::Palette;
use std::{cell::Cell, path::PathBuf, time::Instant};

/// Which folder a host means. Hosts choose their own keys.
pub type Key = u64;

/// The columns beside the name that a list can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Details {
    pub widths: Widths,
    pub size: bool,
    pub modified: bool,
    pub kind: bool,
    pub permissions: bool,
}

impl Default for Details {
    fn default() -> Self {
        Self {
            widths: Widths::default(),
            size: true,
            modified: true,
            kind: false,
            permissions: false,
        }
    }
}

/// How one folder is drawn this frame.
#[derive(Clone)]
pub struct Look {
    pub palette: Palette,
    pub width: f32,
    /// Selection is drawn in the accent here, and neutral in a folder that is not in use.
    pub active: bool,
    /// Folders are drawn as this computer's, in paper, rather than as elsewhere's.
    pub local: bool,
    /// The listing is out of date and cannot be acted on: it is drawn fainter.
    pub stale: bool,
    pub details: Details,
    /// What the heading row says beside Name, in place of the count.
    pub summary: Option<SharedString>,
    /// The summary is about something that would happen, and is drawn stronger.
    pub summary_strong: bool,
    /// Sorting from the headings is switched off.
    pub fixed_order: bool,
    /// How visible the rows are, for a folder that has only just opened.
    pub opacity: f32,
    pub reduce_motion: bool,
}

impl Look {
    /// A folder in use, on this computer, with nothing special about it.
    pub fn plain(palette: Palette, width: f32) -> Self {
        Self {
            palette,
            width,
            active: true,
            local: true,
            stale: false,
            details: Details::default(),
            summary: None,
            summary_strong: false,
            fixed_order: false,
            opacity: 1.,
            reduce_motion: false,
        }
    }
}

/// What a host knows about a row that the listing does not say.
#[derive(Default, Clone)]
pub struct Mark {
    /// Words after the name, in the quieter tone.
    pub note: Option<SharedString>,
    /// The note is about something wrong, and is drawn in the accent.
    pub alarm: bool,
    /// The row fills in to this share as something arrives into it. The number tells one
    /// arrival from another, so each eases from where it was.
    pub fill: Option<(u64, f32)>,
    /// Words where the size would be, such as "62%".
    pub amount: Option<SharedString>,
    /// Words where the date would be, such as "Uploading", "Waiting" or "Just now".
    pub when: Option<SharedString>,
    /// Those words are about something moving, and are drawn in the accent.
    pub moving: bool,
    /// Buttons at the end of the row. The last is the one to press.
    pub answers: Vec<SharedString>,
    /// Drawn fainter: cut, waiting its turn, or not allowed.
    pub dim: bool,
    /// How strongly the row is lit for having just arrived, from 0 to 1.
    pub flash: f32,
    /// The name is being typed: this field is drawn in its place.
    pub field: Option<AnyView>,
}

/// A row for something the listing does not hold yet: a file on its way, a folder being
/// named. It is shown where it will sort.
#[derive(Clone)]
pub struct Ghost {
    /// Tells this ghost from the others when it is clicked.
    pub id: u64,
    pub entry: Entry,
    pub mark: Mark,
    /// The folder it belongs in, when that is one opened in place below this one.
    pub under: Option<Location>,
}

/// The row an intent is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Row(usize),
    Ghost(u64),
}

/// What the user meant by something they did in a folder.
#[derive(Clone, Debug)]
pub enum Intent {
    Resize(Resize),
    /// The pointer went down inside the folder.
    Focus,
    Select {
        row: usize,
        extend: bool,
        toggle: bool,
        /// Scroll the row into view, for keyboard movement.
        reveal: bool,
    },
    Deselect,
    /// Open a row: go into a folder, or do what the host does with a file.
    Open(usize),
    /// The menu for a row, or for the folder when no row was under the pointer.
    Menu {
        row: Option<usize>,
        at: Point<Pixels>,
    },
    Sort(Column),
    /// The menu of ways to order the folder, asked for on a heading.
    Order {
        at: Point<Pixels>,
    },
    /// Open or close a folder in place, in a tree.
    Unfold {
        row: usize,
        open: bool,
    },
    /// Go somewhere else, and select a name there once it is listed.
    Go {
        to: Location,
        reveal: Option<String>,
    },
    /// The folder above this one.
    Up,
    /// A button on a row was pressed, counted from the left.
    Answer {
        target: Target,
        choice: usize,
    },
    /// A ghost row was clicked.
    Ghost(u64),
    /// Rows dragged from a folder were let go here, on a folder row or on the folder.
    Drop {
        from: Key,
        generation: u64,
        onto: Option<usize>,
    },
    /// Files dragged from another program were let go here.
    DropPaths {
        paths: Vec<PathBuf>,
        onto: Option<usize>,
    },
    /// The button under an empty folder's sentence was pressed.
    Mend,
}

/// What the views of one folder keep between frames.
#[derive(Default)]
pub struct State {
    pub widths: Widths,
    pub(crate) list: UniformListScrollHandle,
    /// How many tiles the icon layout fits across, as last drawn.
    pub(crate) across: Cell<usize>,
    /// What has been typed to jump to a name, and when the last letter came.
    pub(crate) typed: std::cell::RefCell<Option<(String, Instant)>>,
}

impl State {
    /// The last laid-out viewport, excluding partially visible action rows.
    pub fn sees(&self, mode: Mode, line: usize) -> bool {
        let list = self.list.0.borrow();
        let Some(size) = &list.last_item_size else {
            return false;
        };
        let item = if mode == Mode::Icons {
            line / self.across.get().max(1)
        } else {
            line
        };
        // GPUI stores the padded viewport in ItemSize::item.
        let h = px(if mode == Mode::Icons {
            grid::TILE_HEIGHT
        } else {
            kit::metric::ROW
        });
        let y = h * item as f32 + list.base_handle.offset().y;
        y >= px(0.) && y + h <= size.item.height
    }

    /// What is being typed to jump to a name, while it is still fresh.
    pub fn typing(&self) -> Option<String> {
        self.typed
            .borrow()
            .as_ref()
            .filter(|(_, at)| at.elapsed() < keys::PAUSE)
            .map(|(typed, _)| typed.clone())
    }

    /// Time left on the current type-to-select sequence, without copying its text.
    pub fn typing_left(&self) -> Option<std::time::Duration> {
        let typed = self.typed.borrow();
        keys::PAUSE.checked_sub(typed.as_ref()?.1.elapsed())
    }

    /// Forget what was being typed.
    pub fn stop_typing(&self) {
        *self.typed.borrow_mut() = None;
    }
}

impl State {
    /// Scroll to the row a folder asked to have in view. Call once a frame, before drawing.
    pub fn follow(&self, folder: &mut Folder, mut ghosts: Vec<Ghost>) {
        let Some(row) = folder.scroll_to.take() else {
            return;
        };
        let row = lines::Lines::new(folder, &mut ghosts).line_of(row);
        let item = match folder.mode() {
            Mode::Icons => row / self.across.get().max(1),
            _ => row,
        };
        self.list.scroll_to_item(item, ScrollStrategy::Nearest);
    }
}

/// The view that owns the folders.
pub trait Host: Sized + 'static {
    fn folder(&self, key: Key) -> Option<&Folder>;
    fn look(&self, key: Key) -> Look;
    fn state(&self, key: Key) -> &State;
    /// What to say about a listed row beyond what the listing says.
    fn mark(&self, _key: Key, _row: usize, _entry: &Entry) -> Mark {
        Mark::default()
    }
    /// Rows for things that are not listed yet.
    fn ghosts(&self, _key: Key) -> Vec<Ghost> {
        Vec::new()
    }
    /// Everything waiting for an answer, listed or not. A list asks on the row itself;
    /// layouts with no room for buttons draw these as rows above their own shape.
    fn asking(&self, _key: Key) -> Vec<Ghost> {
        Vec::new()
    }
    /// A small picture to draw in place of an entry's object, where the layout has room.
    fn picture(
        &self,
        _key: Key,
        _row: usize,
        _entry: &Entry,
    ) -> Option<std::sync::Arc<RenderImage>> {
        None
    }
    /// The sentence for a folder with nothing to list. `None` leaves it to [`Empty::of`].
    fn empty(&self, _key: Key) -> Option<Empty> {
        None
    }
    fn act(&mut self, key: Key, intent: Intent, window: &mut Window, cx: &mut Context<Self>);
}

/// Make the usual change to a folder for the intents that have one. True when the folder
/// changed in a way that may need listings read: see [`Folder::wanted`].
pub fn apply(folder: &mut Folder, intent: &Intent) -> bool {
    match *intent {
        Intent::Select {
            row,
            extend,
            toggle,
            reveal,
        } => {
            folder.select(row, extend, toggle);
            if reveal {
                folder.scroll_to = Some(row);
            }
            folder.mode() == Mode::Columns
        }
        Intent::Deselect => {
            folder.clear_selection();
            false
        }
        Intent::Sort(column) => {
            folder.sort_by(column);
            false
        }
        Intent::Unfold { row, open } => {
            folder.unfold(row, open);
            folder.scroll_to = folder.focus;
            true
        }
        _ => false,
    }
}

/// The body of a folder in its own layout: the rows, tiles or columns, or the sentence
/// that says why there are none.
pub fn folder<H: Host>(host: &mut H, key: Key, cx: &Context<H>) -> AnyElement {
    let Some(folder) = host.folder(key) else {
        return div().into_any_element();
    };
    let look = host.look(key);
    let ghosts = host.ghosts(key);
    let pinned = host.asking(key);
    if folder.rows() == 0
        && ghosts.is_empty()
        && pinned.is_empty()
        && folder.mode() != Mode::Columns
    {
        let empty = host.empty(key).unwrap_or_else(|| Empty::of(folder));
        return empty::draw(empty, key, &look, cx).into_any_element();
    }
    let path = folder.path.label();
    let body = match folder.mode() {
        Mode::List | Mode::Tree => list::draw(host, key, ghosts, cx).into_any_element(),
        Mode::Icons => grid::draw(host, key, &look, ghosts, cx).into_any_element(),
        Mode::Columns => columns::draw(host, key, &look, ghosts, cx).into_any_element(),
    };
    let asking: Vec<AnyElement> = pinned
        .iter()
        .map(|g| row::asking(g, key, &look, cx))
        .collect();
    let p = look.palette;
    div()
        .id(("explorer", key))
        .role(Role::ListBox)
        .aria_label(path)
        .size_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .opacity(look.opacity)
        .when(!asking.is_empty(), |area| {
            area.child(
                div()
                    .id(("pending", key))
                    .max_h(px(3. * kit::metric::ROW + 8.))
                    .overflow_y_scroll()
                    .flex_none()
                    .pt(px(4.))
                    .pb(px(4.))
                    .border_b_1()
                    .border_color(p.line)
                    .children(asking),
            )
        })
        .child(div().flex_1().min_h_0().child(body))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |host, _, w, cx| {
                host.act(key, Intent::Focus, w, cx);
                host.act(key, Intent::Deselect, w, cx);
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
        .drag_over::<Dragged>(move |style, dragged, _, _| {
            if dragged.from != key {
                style.bg(p.selected_idle)
            } else {
                style
            }
        })
        .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(p.selected_idle))
        .on_drop(cx.listener(move |host, dragged: &Dragged, w, cx| {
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
        .into_any_element()
}
