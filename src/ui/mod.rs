//! GPUI owns window state. Tokio workers signal the foreground executor only
//! when work is ready, so an idle file manager has no periodic redraw loop.
mod actions;
mod controller;
mod format;
mod icons;
pub(crate) mod input;
mod model;
mod state;
pub(crate) mod theme;
mod views;
pub(crate) mod widgets;
pub(crate) use icons::image_frame;
pub(crate) use model::sides::Table;
pub use state::View;

use crate::{
    app::{App as Model, Comparison, Status},
    pane::Side,
};
use actions::Action;
use gpui::{prelude::*, *};
use input::Input;
use state::{Dialog, Focus};
use std::{borrow::Cow, time::Duration};
use theme::{Palette, metric};
// GPUI also exports a native video surface on macOS.
use widgets::{surface, *};

/// `frame` says who draws the title bar. The desktop keeps its own, on its rail; a small
/// window such as a password prompt leaves it to the system.
#[derive(Clone, Copy, PartialEq)]
pub enum Frame {
    System,
    Rail,
}

pub fn launch<T: Render + 'static>(
    title: &'static str,
    frame: Frame,
    initial: [f32; 2],
    minimum: [f32; 2],
    make: impl FnOnce(&mut Window, &mut Context<T>) -> T + 'static,
) {
    gpui_platform::application().run(move |cx| {
        cx.set_text_rendering_mode(TextRenderingMode::Grayscale);
        let fonts = [
            include_bytes!("../../assets/Inter-420.ttf").as_slice(),
            include_bytes!("../../assets/Inter-590.ttf").as_slice(),
        ]
        .map(Cow::Borrowed);
        cx.text_system()
            .add_fonts(fonts.into())
            .expect("bundled Inter fonts");
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(initial[0]), px(initial[1])), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(minimum[0]), px(minimum[1]))),
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                appears_transparent: frame == Frame::Rail,
                // The three lights sit on the rail's centre line.
                traffic_light_position: (frame == Frame::Rail).then(|| point(px(14.), px(16.))),
            }),
            window_decorations: (frame == Frame::Rail).then_some(WindowDecorations::Client),
            app_id: Some("elsewhere".to_owned()),
            ..Default::default()
        };
        let open = cx.open_window(options, move |w, cx| {
            w.set_window_title(title);
            cx.new(|cx| make(w, cx))
        });
        cx.spawn(async move |cx| {
            if let Err(e) = open.await {
                eprintln!("Could not open {title}. {e:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Address,
    Filter(Side),
    Prompt,
}
#[derive(Clone, Copy)]
enum Menu {
    Batch,
    Places,
    Protocols(usize),
    Host,
    Folder(Side),
    File(Side, usize),
    Pair,
    RemovePair(usize),
    Settings,
}

#[derive(Default, Clone, Copy)]
struct Layout {
    width: f32,
    height: f32,
    sidebar: f32,
    compact: bool,
    seam: f32,
    gutter: f32,
}
impl Layout {
    fn new(width: f32, height: f32, view: &View, connected: bool) -> Self {
        let compact = width < metric::COMPACT_BELOW;
        let sidebar = if connected && width >= metric::SIDEBAR_FROM && view.sidebar == Some(true) {
            metric::SIDEBAR
        } else {
            0.
        };
        // The folders fill the window edge to edge; only comparing still spaces its columns.
        let gutter = 0.;
        let space = width - sidebar - gutter * 3.;
        let seam = if compact {
            width
        } else {
            let left = (space * view.split.unwrap_or(0.5))
                .round()
                .clamp(metric::PANE_MIN, space - metric::PANE_MIN);
            sidebar + left + gutter * 1.5
        };
        Self {
            width,
            height,
            sidebar,
            compact,
            seam,
            gutter,
        }
    }
    fn pane(self, side: Side) -> f32 {
        if self.compact {
            self.width - self.gutter * 2.
        } else if side == Side::Local {
            self.seam - self.sidebar - self.gutter * 1.5
        } else {
            self.width - self.seam - self.gutter * 1.5
        }
    }

    fn split_at(self, x: f32) -> f32 {
        (x - self.sidebar - self.gutter * 1.5) / (self.width - self.sidebar - self.gutter * 3.)
    }
}

pub struct Desktop {
    app: Model,
    focus: FocusHandle,
    input: Entity<Input>,
    remember_login: Option<u64>,
    login_field: Option<(u64, Entity<Input>)>,
    editing: Option<Field>,
    palette: Palette,
    dark: bool,
    layout: Layout,
    menu: Option<(Menu, Point<Pixels>)>,
    lists: [UniformListScrollHandle; 2],
    comparison: UniformListScrollHandle,
    choices: ScrollHandle,
    destination: views::workspace::context::Destination,
    /// Kept from the last frame so the rail can measure what it writes.
    text: Option<std::rc::Rc<WindowTextSystem>>,
    /// The window has no title bar from the system, so the rail carries its buttons.
    own_frame: bool,
    maximized: bool,
    /// The pointer went down on an empty part of the rail and has not moved yet.
    grabbed: bool,
    resizing: bool,
    hot_conflict: [Option<u64>; 2],
    progress_timer: Option<Task<()>>,
}

impl Desktop {
    pub fn new(
        app: Model,
        updates: async_channel::Receiver<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let dark = app
            .view
            .preferences
            .dark
            .unwrap_or_else(|| system_dark(window));
        let palette = Palette::of(dark);
        let input = cx.new(|cx| Input::new(false, palette, cx));
        cx.subscribe(&input, |this, field, _: &input::Changed, cx| {
            let text = field.read(cx).value.clone();
            match this.editing {
                Some(Field::Address) => {
                    this.app.view.address = text;
                    this.app.view.connection_error = None;
                    this.app.view.connect.cursor = None;
                    this.app.view.connect.details = false;
                    this.choices.set_offset(Point::default());
                }
                Some(Field::Filter(s)) => {
                    this.app.view.search_text = text.clone();
                    this.app.apply(Action::Filter(s, text));
                }
                Some(Field::Prompt) => this.app.view.prompt = text,
                None => return,
            }
            cx.notify();
        })
        .detach();
        cx.observe_window_activation(window, |this, w, _| {
            if w.is_window_active() {
                this.app.reload_hosts()
            }
        })
        .detach();
        cx.observe_window_appearance(window, |this, _, cx| {
            if this.app.view.preferences.dark.is_none() {
                cx.notify();
            }
        })
        .detach();
        let entity = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            entity
                .update(cx, |this, cx| {
                    if this.app.busy() || !this.app.edits.is_empty() {
                        if !this.app.view.quitting {
                            this.ask(Dialog::Quit, "");
                            cx.notify();
                        }
                        false
                    } else {
                        true
                    }
                })
                .unwrap_or(true)
        });
        cx.spawn(async move |entity, cx| {
            while updates.recv().await.is_ok() {
                if entity
                    .update(cx, |this, cx| {
                        this.app.update();
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Self {
            app,
            focus,
            input,
            remember_login: None,
            login_field: None,
            editing: None,
            palette,
            dark,
            layout: Layout::default(),
            menu: None,
            lists: Default::default(),
            comparison: Default::default(),
            choices: Default::default(),
            destination: Default::default(),
            text: None,
            own_frame: false,
            maximized: false,
            grabbed: false,
            resizing: false,
            hot_conflict: [None; 2],
            progress_timer: None,
        }
    }

    fn ask(&mut self, dialog: Dialog, prompt: impl Into<String>) {
        self.dismiss();
        self.app.view.ask(dialog, prompt.into())
    }
    fn dismiss(&mut self) {
        self.app.search = None;
        if matches!(
            self.app.view.dialog,
            Some(Dialog::Preview(..) | Dialog::Versions(..))
        ) {
            self.app.apply(Action::ClosePreview)
        }
        // The details form always returns to the address it was opened from.
        self.app.view.dialog =
            if self.connected() && matches!(self.app.view.dialog, Some(Dialog::Server(_))) {
                Some(Dialog::Connect)
            } else {
                None
            };
        self.menu = None;
    }
    fn connected(&self) -> bool {
        self.app.connection.is_some()
    }
    fn comparing(&self) -> bool {
        !matches!(self.app.comparison, Comparison::Closed)
    }
    fn field(&self) -> Option<Field> {
        if self.menu.is_some()
            || (self.app.view.transfers
                && !self.app.view.sidebar_visible
                && self.app.view.dialog.is_none())
        {
            return None;
        }
        match &self.app.view.dialog {
            Some(Dialog::Connect) => Some(Field::Address),
            Some(Dialog::Transfer(id))
                if self
                    .app
                    .jobs
                    .find(*id)
                    .is_some_and(|(_, j)| matches!(j.status, Status::Conflict(_))) =>
            {
                Some(Field::Prompt)
            }
            Some(
                Dialog::Rename(..)
                | Dialog::GoTo(_)
                | Dialog::NewFolder(_)
                | Dialog::SiteAddress(_)
                | Dialog::SiteName(..)
                | Dialog::Bandwidth
                | Dialog::Find(_)
                | Dialog::Permissions(_)
                | Dialog::Prefix(_)
                | Dialog::Editor
                | Dialog::Pin,
            ) => Some(Field::Prompt),
            Some(_) => None,
            None if !self.connected() && !self.app.view.connect.local => {
                (!self.app.connecting()).then_some(Field::Address)
            }
            None if self.comparing() => None,
            None => self
                .app
                .view
                .search
                .filter(|s| !self.layout.compact || *s == self.app.active)
                .map(Field::Filter),
        }
    }

    fn sync_input(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.app.view.dialog, Some(Dialog::Server(_))) {
            self.editing = None;
            return;
        }
        let field = self.field();
        let changed = field != self.editing;
        self.editing = field;
        let v = &mut self.app.view;
        let (value, request, hint) = match field {
            Some(Field::Address) => (
                &v.address,
                &mut v.connect.focus,
                "sam@studio, SSH alias or URL",
            ),
            Some(Field::Filter(_)) => (&v.search_text, &mut v.focus_search, "Filter files"),
            Some(Field::Prompt) => (
                &v.prompt,
                &mut v.focus_prompt,
                match v.dialog {
                    Some(Dialog::Editor) => "System default",
                    Some(Dialog::SiteAddress(_)) => "Server address",
                    Some(Dialog::SiteName(..)) => "Site name",
                    Some(Dialog::Bandwidth) => "KiB/s",
                    Some(Dialog::Find(_)) => "*.txt",
                    Some(Dialog::Prefix(_)) => "Prefix",
                    Some(Dialog::Permissions(_)) => "640",
                    Some(Dialog::GoTo(_)) => "Path or ~/folder",
                    Some(Dialog::Pin) => "Pair name",
                    _ => "Name",
                },
            ),
            None => {
                if changed || !self.focus.is_focused(w) {
                    self.focus.focus(w, cx)
                }
                return;
            }
        };
        let request = std::mem::take(request);
        let reset = changed || request != Focus::Leave || *value != self.input.read(cx).value;
        if reset || self.input.read(cx).palette.ink != self.palette.ink {
            self.input.update(cx, |editor, cx| {
                editor.hint = hint;
                editor.palette = self.palette;
                if reset {
                    editor.reset(value, request == Focus::TakeAndSelect, w, cx);
                } else {
                    cx.notify()
                }
            });
        }
    }

    fn update_motion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if (self.app.busy() || self.app.connecting()) && self.progress_timer.is_none() {
            self.progress_timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.progress_timer = None;
                    cx.notify()
                });
            }));
        }
        let v = &mut self.app.view;
        let mut moving = false;
        for side in &mut v.arrivals {
            side.retain(|(_, t)| t.elapsed().as_millis() < 650);
            moving |= !side.is_empty();
        }
        moving |= v
            .opened
            .iter()
            .flatten()
            .any(|t| t.elapsed().as_millis() < 100);
        if moving && !v.preferences.reduce_motion {
            window.request_animation_frame()
        }
    }
}
pub fn system_dark(window: &Window) -> bool {
    matches!(
        window.appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}
impl Render for Desktop {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.app.view.quitting && !self.app.busy() {
            w.remove_window();
        }
        self.dark = self
            .app
            .view
            .preferences
            .dark
            .unwrap_or_else(|| system_dark(w));
        self.palette = Palette::of(self.dark);
        self.text = Some(w.text_system().clone());
        self.maximized = w.is_maximized();
        // macOS draws its own lights on the rail. Windows always leaves the buttons to us;
        // Linux does when the compositor agreed to client decorations.
        self.own_frame = cfg!(target_os = "windows")
            || cfg!(not(target_os = "macos"))
                && matches!(w.window_decorations(), Decorations::Client { .. });
        let size = w.viewport_size();
        self.layout = Layout::new(
            size.width.into(),
            size.height.into(),
            &self.app.view,
            self.connected(),
        );
        // A docked queue shouldn't become a blocking popup when the window shrinks.
        if self.app.view.sidebar_visible && self.layout.sidebar == 0. {
            self.app.view.transfers = false;
        }
        self.app.view.sidebar_visible = self.layout.sidebar > 0.;
        if self.app.login().is_some() {
            self.sync_login(w, cx);
        } else {
            self.login_field = None;
            self.sync_input(w, cx);
        }
        self.update_motion(w, cx);
        let p = self.palette;
        let mut root = base(p)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, w, cx| {
                // Hand the window to the system only once the pointer really drags it. A
                // plain click on the rail must not leave the window following the pointer.
                if std::mem::take(&mut this.grabbed) && e.dragging() {
                    w.start_window_move();
                    return;
                }
                if this.resizing && e.dragging() {
                    let layout = this.layout;
                    this.app.view.split = Some(layout.split_at(e.position.x.into()));
                    cx.notify();
                } else {
                    this.resizing = false;
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    this.resizing = false;
                    this.grabbed = false
                }),
            );
        root = root.bg(p.back).child(self.workspace(cx));
        if self.own_frame && !self.maximized && cfg!(not(target_os = "windows")) {
            root = root.children(self.frame_edges(cx));
        }
        if self.app.view.transfers && !self.app.view.sidebar_visible {
            root = root.child(self.queue_overlay(cx));
        }
        if let Some(challenge) = self.app.login() {
            return root.child(self.sign_in(challenge, cx));
        }
        if let Some(dialog) = self.app.view.dialog.clone() {
            root = root.child(self.dialog(dialog, cx));
        }
        if let Some((menu, point)) = self.menu {
            root = root.child(self.popup(menu, point, cx));
        }
        if let Some((message, at)) = &self.app.view.notice
            && at.elapsed() < Duration::from_secs(6)
        {
            root = root.child(
                row()
                    .absolute()
                    .bottom(px(18.))
                    .left_0()
                    .right_0()
                    .justify_center()
                    .child(
                        surface(p)
                            .max_w(px((self.layout.width - 32.).min(520.)))
                            .px(px(14.))
                            .py(px(9.))
                            .text_size(px(12.))
                            .child(message.clone())
                            .tap("dismiss-notice", cx, |this| this.app.view.notice = None),
                    ),
            );
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::{Layout, Side, View, metric};

    #[test]
    fn native_layout_matches_the_workspace_at_default_size() {
        let layout = Layout::new(1240., 768., &View::default(), true);
        assert_eq!(layout.sidebar, 0.);
        assert_eq!(layout.seam, 620.);
        assert_eq!(layout.pane(Side::Local), 620.);
        assert_eq!(layout.pane(Side::Remote), 620.);
    }

    #[test]
    fn resizing_preserves_both_panes_or_shows_one_full_width() {
        for width in [400., 639., 640., 959., 960., 1180.] {
            for split in [-1., 0.5, 2.] {
                let view = View {
                    split: Some(split),
                    ..View::default()
                };
                let layout = Layout::new(width, 420., &view, true);
                let local = layout.pane(Side::Local);
                let remote = layout.pane(Side::Remote);
                if width < metric::COMPACT_BELOW {
                    assert!(layout.compact);
                    assert_eq!(local, remote);
                    assert_eq!(local + layout.gutter * 2., width);
                } else {
                    assert!(local >= metric::PANE_MIN && remote >= metric::PANE_MIN);
                    assert_eq!(layout.sidebar + local + remote + layout.gutter * 3., width);
                    let ratio = layout.split_at(layout.seam);
                    assert!((ratio - local / (local + remote)).abs() < 0.001);
                }
            }
        }
    }
}
