//! The window. GPUI owns its state; Tokio workers signal the foreground executor only when
//! work is ready, so an idle file manager has no periodic redraw loop.
mod action;
mod compare;
mod connect;
mod keyboard;
mod menus;
mod sheets;
mod state;
mod transfers;
mod wake;
mod words;
mod workspace;

use crate::model::{Model, Stage, Status, TabId};
use action::{Act, Action};
use engine::Side;
use gpui::{prelude::*, *};
use kit::{
    Icon, Input, Palette, STRONG, Tap, base, button, caption, col, control, detail, glyph, hint,
    label, metric, primary, row, surface, tick,
    window::{Chrome, Framed, system_dark},
    word,
};
use state::{Dialog, Field, Focus, Menu, Named, Naming, View};
use std::{collections::HashMap, time::Duration};

#[derive(Default, Clone, Copy)]
struct Layout {
    width: f32,
    height: f32,
    shelf: f32,
    /// The window is too narrow for two folders: only the side in use is shown.
    compact: bool,
    seam: f32,
}

impl Layout {
    fn new(width: f32, height: f32, shelf: bool, split: Option<f32>) -> Self {
        let compact = width < metric::COMPACT_BELOW;
        let shelf = if shelf && width >= metric::SIDEBAR_FROM {
            metric::SIDEBAR
        } else {
            0.
        };
        let space = width - shelf;
        let seam = if compact {
            width
        } else {
            let left = (space * split.unwrap_or(0.5))
                .round()
                .clamp(metric::PANE_MIN, space - metric::PANE_MIN);
            shelf + left
        };
        Self {
            width,
            height,
            shelf,
            compact,
            seam,
        }
    }

    fn pane(self, side: Side) -> f32 {
        if self.compact {
            self.width
        } else if side == Side::Left {
            self.seam - self.shelf
        } else {
            self.width - self.seam
        }
    }

    /// Where one side's folder starts, from the window's left edge.
    fn left_of(self, side: Side) -> f32 {
        if self.compact || side == Side::Left {
            self.shelf
        } else {
            self.seam
        }
    }

    fn split_at(self, x: f32) -> f32 {
        (x - self.shelf) / (self.width - self.shelf)
    }
}

pub struct Desktop {
    app: Model,
    view: View,
    focus: FocusHandle,
    input: Entity<Input>,
    remember_login: Option<u64>,
    login_field: Option<(u64, Entity<Input>)>,
    editing: Option<Field>,
    palette: Palette,
    dark: bool,
    layout: Layout,
    menu: Option<(Menu, Point<Pixels>)>,
    /// What the folder views of each tab keep between frames.
    states: HashMap<TabId, explorer::view::State>,
    /// For a folder that has no state yet.
    blank: explorer::view::State,
    /// What is on its way into the folders in front, worked out once a frame.
    landing: HashMap<TabId, workspace::Landing>,
    /// Picture files a layout wanted to draw this frame and had no picture of yet.
    pictures_wanted: std::cell::RefCell<Vec<crate::model::PictureId>>,
    text_lists: std::cell::RefCell<[Option<(u64, ListState)>; 2]>,
    /// What the open info sheet shows.
    info: Option<sheets::Info>,
    /// A side waiting for the system's folder picker, which needs the window to open.
    pending_browse: Option<Side>,
    /// When something was last moved to the trash, while putting it back is on offer.
    binned: Option<std::time::Instant>,
    comparison: UniformListScrollHandle,
    suggestions: Option<crate::model::Suggestions>,
    matches: UniformListScrollHandle,
    match_index: usize,
    choices: ScrollHandle,
    /// Kept from the last frame so the rail can measure what it writes.
    text: Option<std::rc::Rc<WindowTextSystem>>,
    /// The window has no title bar from the system, so the rail stands in for it.
    chrome: Chrome,
    resizing: bool,
    column_drag: Option<explorer::view::Resize>,
    wake: wake::Wake,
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
        let dark = app.preferences.dark.unwrap_or_else(|| system_dark(window));
        let palette = Palette::of(dark);
        let input = cx.new(|cx| Input::new(false, palette, cx));
        cx.subscribe(&input, |this, field, _: &kit::input::Changed, cx| {
            let text = field.read(cx).value.clone();
            match this.editing {
                Some(Field::Address(tab)) => {
                    if let Some(tab) = this.app.folders.tab_mut(tab) {
                        tab.ask.address = text;
                        tab.ask.error = None;
                        tab.ask.cursor = None;
                        tab.ask.details = false;
                    }
                    this.choices.set_offset(Point::default());
                }
                Some(Field::Filter(side)) => {
                    this.view.filter_text = text.clone();
                    this.apply(Action::Filter(side, text));
                }
                Some(Field::Path(side)) => {
                    this.suggestions = this.app.suggest(side, &text);
                    this.view.path_text = text;
                }
                Some(Field::Name(_)) => this.view.name_text = text,
                Some(Field::Prompt) => this.view.prompt = text,
                Some(Field::Second) => this.view.second = text,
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
            if this.app.preferences.dark.is_none() {
                cx.notify();
            }
        })
        .detach();
        let entity = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            entity
                .update(cx, |this, cx| {
                    if this.app.busy() || !this.app.edits.is_empty() {
                        if !this.app.quitting {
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
        let view = View::new(app.preferences.tailnet, &app.preferences.kept);
        Self {
            app,
            view,
            focus,
            input,
            remember_login: None,
            login_field: None,
            editing: None,
            palette,
            dark,
            layout: Layout::default(),
            menu: None,
            states: HashMap::new(),
            blank: Default::default(),
            landing: HashMap::new(),
            pictures_wanted: Default::default(),
            text_lists: Default::default(),
            info: None,
            pending_browse: None,
            binned: None,
            comparison: Default::default(),
            choices: Default::default(),
            suggestions: None,
            matches: Default::default(),
            match_index: 0,
            text: None,
            chrome: Chrome::default(),
            resizing: false,
            column_drag: None,
            wake: wake::Wake::default(),
        }
    }

    fn ask(&mut self, dialog: Dialog, prompt: impl Into<String>) {
        self.dismiss();
        self.view.ask(dialog, prompt.into())
    }

    fn dismiss(&mut self) {
        self.info = None;
        if matches!(
            self.view.dialog,
            Some(Dialog::Preview(..) | Dialog::Versions(..))
        ) {
            self.app.close_preview();
        }
        self.view.dialog = None;
        self.menu = None;
    }

    fn open_menu(&mut self, menu: Menu, at: Point<Pixels>) {
        self.menu = Some((menu, at));
    }

    /// Make an element open a menu where it was clicked.
    fn menu_button(
        &self,
        item: Div,
        id: impl Into<ElementId>,
        menu: Menu,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        item.id(id)
            .cursor_pointer()
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.open_menu(menu, e.position());
                cx.notify();
            }))
    }

    /// The topmost field owns the native input handler. A field that is not being typed
    /// into shows its text as it stands.
    fn editor(&self, field: Field, value: &str, hint: &'static str) -> Div {
        let area = row().flex_1().h_full().overflow_hidden();
        if self.editing == Some(field) {
            area.child(self.input.clone())
        } else if value.is_empty() {
            area.child(label(hint).text_color(self.palette.ink_3))
        } else {
            area.child(label(value.to_owned()))
        }
    }

    fn comparing(&self) -> bool {
        self.app.comparison.is_open()
    }

    /// The side whose folder is on show when the window has room for only one.
    fn shown(&self) -> Side {
        self.app.folders.active
    }

    fn visible(&self, side: Side) -> bool {
        !self.layout.compact || self.shown() == side
    }

    /// The side with the keyboard, when its folder is still asking where to go.
    fn asking(&self) -> Option<TabId> {
        let tab = self.app.folders.front(self.app.folders.active);
        (self.app.stage(tab.id) == Stage::Asking).then_some(tab.id)
    }

    /// The field that should have the keyboard this frame.
    fn field(&self) -> Option<Field> {
        if self.menu.is_some() {
            return None;
        }
        match &self.view.dialog {
            Some(Dialog::Transfer(id))
                if self
                    .app
                    .jobs
                    .find(*id)
                    .is_some_and(|(_, j)| matches!(j.status, Status::Conflict(_))) =>
            {
                Some(Field::Prompt)
            }
            Some(Dialog::Rename(_)) => Some(if self.view.on_second {
                Field::Second
            } else {
                Field::Prompt
            }),
            Some(
                Dialog::SiteAddress(_)
                | Dialog::SiteName(..)
                | Dialog::FileLimit
                | Dialog::Bandwidth
                | Dialog::Find(_)
                | Dialog::Editor
                | Dialog::Pin,
            ) => Some(Field::Prompt),
            Some(_) => None,
            None if self.view.transfers && !self.view.shelf => None,
            None if self.comparing() => None,
            None => {
                let active = self.app.folders.active;
                let front = self.app.folders.front(active).id;
                if let Some(naming) = &self.view.naming
                    && self.app.folders.is_front(naming.tab)
                {
                    Some(Field::Name(naming.tab))
                } else if let Some(side) = self.view.path.filter(|&s| self.visible(s)) {
                    Some(Field::Path(side))
                } else if let Some(side) = self.view.filter.filter(|&s| self.visible(s)) {
                    Some(Field::Filter(side))
                } else {
                    self.asking().map(|_| Field::Address(front))
                }
            }
        }
    }

    fn sync_input(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.view.dialog, Some(Dialog::Server(_))) {
            self.editing = None;
            return;
        }
        let field = self.field();
        let changed = field != self.editing;
        if changed {
            self.suggestions = None;
        }
        self.editing = field;
        let v = &mut self.view;
        let empty = String::new();
        let (value, request, hint): (&String, &mut Focus, &'static str) = match field {
            Some(Field::Address(tab)) => (
                self.app
                    .folders
                    .tab(tab)
                    .map_or(&empty, |tab| &tab.ask.address),
                &mut v.focus_address,
                "Host, alias or user@host",
            ),
            Some(Field::Filter(_)) => (&v.filter_text, &mut v.focus_field, "Filter this folder"),
            Some(Field::Path(_)) => (&v.path_text, &mut v.focus_field, "Path or ~/folder"),
            Some(Field::Name(_)) => (&v.name_text, &mut v.focus_field, "Name"),
            Some(Field::Second) => (&v.second, &mut v.focus_prompt, "Replace with"),
            Some(Field::Prompt) => (
                &v.prompt,
                &mut v.focus_prompt,
                match v.dialog {
                    Some(Dialog::Editor) => "System default",
                    Some(Dialog::SiteAddress(_)) => "Server address",
                    Some(Dialog::SiteName(..)) => "Site name",
                    Some(Dialog::FileLimit) => "Files at once",
                    Some(Dialog::Bandwidth) => "KiB/s",
                    Some(Dialog::Find(_)) => "*.txt",
                    Some(Dialog::Rename(_)) => "Part of each name",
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
            let value = value.clone();
            // A name is selected up to its extension, which is usually meant to stay.
            let stem = matches!(field, Some(Field::Name(_)))
                .then(|| value.rfind('.').filter(|&at| at > 0))
                .flatten();
            self.input.update(cx, |editor, cx| {
                editor.hint = hint;
                editor.palette = self.palette;
                if reset {
                    editor.reset(&value, request == Focus::TakeAndSelect, w, cx);
                    if let Some(stem) = stem.filter(|_| request == Focus::TakeAndSelect) {
                        editor.select(0..stem, cx);
                    }
                } else {
                    cx.notify()
                }
            });
        }
    }

    fn update_motion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.app.busy() || self.app.connecting() {
            self.wake.within(Duration::from_millis(100), cx);
        }
        let mut moving = false;
        for tab in self.app.folders.iter_mut() {
            tab.arrivals.retain(|(_, t)| t.elapsed().as_millis() < 650);
            moving |= !tab.arrivals.is_empty();
            moving |= tab.opened.is_some_and(|t| t.elapsed().as_millis() < 100);
        }
        // A name being typed to jump to shows for as long as it would still grow.
        let typing = self.states.values().any(|state| state.typing().is_some());
        if typing {
            self.wake.within(Duration::from_millis(950), cx);
        }
        if moving && !self.app.preferences.reduce_motion {
            window.request_animation_frame()
        }
    }
}

impl Desktop {
    /// What was just moved to the trash, with the way to put it back for a few seconds.
    fn binned_toast(&mut self, cx: &Context<Self>) -> Option<Div> {
        let p = self.palette;
        // Putting it back is on offer for this long.
        const OFFER: Duration = Duration::from_secs(8);
        let left = self
            .binned
            .and_then(|at| OFFER.checked_sub(at.elapsed()))
            .filter(|_| !self.app.binned.is_empty());
        let Some(left) = left else {
            self.binned = None;
            return None;
        };
        self.wake.within(left, cx);
        let count = self.app.binned.len();
        let words = match count {
            1 => "1 item moved to Trash".to_owned(),
            n => format!("{n} items moved to Trash"),
        };
        let mut toast = surface(p)
            .flex_row()
            .items_center()
            .h(px(38.))
            .pl(px(10.))
            .pr(px(6.))
            .gap(px(8.))
            .child(glyph(Icon::Trash, p.ink_2))
            .child(word(words));
        if engine::files::CAN_RESTORE {
            toast = toast.child(button("Undo", p).bg(p.pill).font_weight(STRONG).tap(
                "undo-trash",
                cx,
                |d: &mut Self| {
                    d.binned = None;
                    d.app.restore()
                },
            ));
        }
        toast = toast.child(control(Icon::Close, p).size(px(24.)).tap(
            "close-trash",
            cx,
            |d: &mut Self| d.binned = None,
        ));
        Some(
            row()
                .absolute()
                .bottom(px(18.))
                .left_0()
                .right_0()
                .justify_center()
                .child(toast),
        )
    }
}

impl Framed for Desktop {
    fn chrome(&mut self) -> &mut Chrome {
        &mut self.chrome
    }

    fn close(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // The same question the system's own button would lead to.
        if self.app.busy() || !self.app.edits.is_empty() {
            self.ask(Dialog::Quit, "");
            cx.notify()
        } else {
            w.remove_window()
        }
    }
}

impl Render for Desktop {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.app.quitting && !self.app.busy() {
            w.remove_window();
        }
        self.dark = self.app.preferences.dark.unwrap_or_else(|| system_dark(w));
        self.palette = Palette::of(self.dark);
        self.text = Some(w.text_system().clone());
        self.chrome.read(w);
        let size = w.viewport_size();
        self.layout = Layout::new(
            size.width.into(),
            size.height.into(),
            self.app.preferences.shelf,
            self.view.split,
        );
        self.view.shelf = self.layout.shelf > 0.;
        if self.app.search.as_ref().is_some_and(|s| {
            self.app.folders.tab(s.tab).and_then(|t| t.node()).as_ref() != Some(&s.root)
                || self.comparing()
        }) {
            self.app.search = None;
        }
        // A transfer started asking somewhere that may be out of view.
        if std::mem::take(&mut self.app.asking) && !self.answer_in_view() {
            self.view.transfers = true;
        }
        for side in [Side::Left, Side::Right] {
            let tab = self.app.folders.front_mut(side);
            let state = self.states.entry(tab.id).or_default();
            state.follow(&mut tab.folder);
        }
        match self.shown_login() {
            Some(id) => self.sync_login(id, w, cx),
            None => {
                self.login_field = None;
                self.sync_input(w, cx);
            }
        }
        // Rows are drawn after this returns, so what they wanted is collected once the
        // frame is done.
        let icons = [Side::Left, Side::Right]
            .iter()
            .any(|&side| self.app.pane(side).mode() == explorer::folder::Mode::Icons);
        if icons {
            let entity = cx.entity();
            w.on_next_frame(move |_, cx| {
                entity.update(cx, |this, _| {
                    for path in this.pictures_wanted.take() {
                        this.app.want_picture(path);
                    }
                });
            });
        }
        if let Some(side) = self.pending_browse.take() {
            self.browse_folder(side, cx);
        }
        self.update_motion(w, cx);
        let p = self.palette;
        let mut root = base(p)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, w, cx| {
                if this.chrome.moved(e, w) {
                    return;
                }
                if let Some(drag) = this.column_drag
                    && e.dragging()
                {
                    if let Some(state) = this.states.get_mut(&drag.key) {
                        drag.update(&mut state.widths, e.position.x.into());
                        cx.notify();
                    }
                } else if this.resizing && e.dragging() {
                    let layout = this.layout;
                    this.view.split = Some(layout.split_at(e.position.x.into()));
                    cx.notify();
                } else {
                    this.column_drag = None;
                    this.resizing = false;
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    this.column_drag = None;
                    this.resizing = false;
                    this.chrome.released()
                }),
            );
        root = root
            .bg(p.back)
            .child(self.workspace(cx))
            .children(self.completions(cx));
        if self.chrome.resizable_edges() {
            root = root.children(kit::window::edges(cx));
        }
        if self.view.transfers && !self.view.shelf {
            root = root.child(self.transfers_popover(cx));
        }
        if let Some(challenge) = self.app.stray_login() {
            root = root.child(self.stray_sign_in(challenge, cx));
        } else if let Some(dialog) = self.view.dialog.clone() {
            root = root.child(self.sheet(dialog, cx));
        }
        if let Some((menu, point)) = self.menu {
            root = root.child(self.popup(menu, point, cx));
        }
        if let Some(toast) = self.binned_toast(cx) {
            root = root.child(toast);
        } else if let Some((message, at)) = &self.app.notice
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
                            .tap("dismiss-notice", cx, |this: &mut Self| {
                                this.app.notice = None
                            }),
                    ),
            );
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::{Layout, Side, metric};

    #[test]
    fn the_two_folders_share_the_window_evenly_at_the_default_size() {
        let layout = Layout::new(1240., 768., false, None);
        assert_eq!(layout.shelf, 0.);
        assert_eq!(layout.seam, 620.);
        assert_eq!(layout.pane(Side::Left), 620.);
        assert_eq!(layout.pane(Side::Right), 620.);
        let shelved = Layout::new(1240., 768., true, None);
        assert_eq!(shelved.shelf, metric::SIDEBAR);
        assert_eq!(shelved.left_of(Side::Left), metric::SIDEBAR);
        assert_eq!(
            shelved.pane(Side::Left) + shelved.pane(Side::Right),
            1240. - metric::SIDEBAR
        );
    }

    #[test]
    fn resizing_keeps_both_folders_or_shows_one_across_the_window() {
        for width in [400., 639., 640., 959., 960., 1180.] {
            for split in [-1., 0.5, 2.] {
                for shelf in [false, true] {
                    let layout = Layout::new(width, 420., shelf, Some(split));
                    let left = layout.pane(Side::Left);
                    let right = layout.pane(Side::Right);
                    if width < metric::COMPACT_BELOW {
                        assert!(layout.compact);
                        assert_eq!(left, right);
                        assert_eq!(left, width);
                    } else {
                        assert!(left >= metric::PANE_MIN && right >= metric::PANE_MIN);
                        assert_eq!(layout.shelf + left + right, width);
                        let ratio = layout.split_at(layout.seam);
                        assert!((ratio - left / (left + right)).abs() < 0.001);
                    }
                }
            }
        }
    }
}
