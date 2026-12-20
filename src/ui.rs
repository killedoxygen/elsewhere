//! The window. GPUI owns its state; Tokio workers signal the foreground executor only when
//! work is ready, so an idle file manager has no periodic redraw loop.
mod action;
mod apps;
mod compare;
mod connect;
mod keyboard;
mod menus;
mod motion;
mod notices;
mod path_picker;
mod placement;
mod settings;
mod sheets;
mod shortcuts;
mod state;
mod transfers;
mod volumes;
mod wake;
mod words;
mod workspace;

use crate::model::{Axis, PaneId, Tile, shortcuts::Command as Cmd};
use crate::model::{Model, Stage, Status, TabId};
use action::{Act, Action};
use engine::Side;
use gpui::{prelude::*, *};
use kit::motion::{Reveal, entrance, popover};
use kit::{
    ButtonLabel, Hint, Icon, Input, Palette, STRONG, Tap, base, button, caption, col, control,
    detail, glyph, label, metric, primary, row, surface, tick,
    window::{Chrome, Framed, system_dark},
    word,
};
use menus::ContextMenu;
use path_picker::PathPicker;
use state::{Dialog, Field, Focus, Menu, Named, Naming, RailField, View};
use std::{collections::HashMap, time::Duration};
use transfers::JobAction;

mod layout;
use layout::{Divider, Layout};

pub struct Desktop {
    app: Model,
    view: View,
    focus: FocusHandle,
    input: Entity<Input>,
    remember_login: Option<u64>,
    login_choice: Option<(u64, connect::Choice)>,
    login_field: Option<(u64, Entity<Input>)>,
    pdf_password: Option<(u64, Entity<Input>)>,
    editing: Option<Field>,
    palette: Palette,
    dark: bool,
    layout: Layout,
    placement: Option<placement::Placement>,
    handoff: Option<placement::Handoff>,
    menu: Option<(Menu, Point<Pixels>)>,
    navigation: menus::Navigation,
    settings: Option<settings::Page>,
    /// What the folder views of each tab keep between frames.
    states: HashMap<TabId, explorer::view::State>,
    /// For a folder that has no state yet.
    blank: explorer::view::State,
    #[cfg(target_os = "linux")]
    wayland: bool,
    /// What is on its way into the folders in front, worked out once a frame.
    landing: HashMap<TabId, workspace::Landing>,
    /// Picture files a layout wanted to draw this frame and had no picture of yet.
    pictures_wanted: std::cell::RefCell<Vec<crate::model::PictureId>>,
    text_lists: std::cell::RefCell<[Option<(u64, ListState)>; 2]>,
    /// What the open info sheet shows.
    info: Option<sheets::Info>,
    /// The tab that asked for the system folder picker.
    pending_browse: Option<TabId>,
    trash: Option<crate::model::Trash>,
    dismissed_review: Option<notices::Pending>,
    update_notice_until: Option<std::time::Instant>,
    comparison: UniformListScrollHandle,
    suggestions: Option<crate::model::Suggestions>,
    matches: UniformListScrollHandle,
    match_index: usize,
    choices: HashMap<TabId, ScrollHandle>,
    /// Kept from the last frame so the rail can measure what it writes.
    text: Option<std::rc::Rc<WindowTextSystem>>,
    /// The window has no title bar from the system, so the rail stands in for it.
    chrome: Chrome,
    resizing: Option<Divider>,
    column_drag: Option<explorer::view::Resize>,
    motion: motion::Motion,
    first_tab: HashMap<PaneId, usize>,
    volumes: volumes::Volumes,
    apps: apps::Applications,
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
                Some(Field::Placement) => this.type_in_pane(text),
                Some(Field::Address(tab)) => {
                    if let Some(tab) = this.app.folders.tab_mut(tab) {
                        tab.ask.address = text;
                        tab.ask.error = None;
                        tab.ask.cursor = None;
                        tab.ask.details = false;
                    }
                    this.choices
                        .entry(tab)
                        .or_default()
                        .set_offset(Point::default());
                }
                Some(Field::Rail(side, field)) => {
                    match field {
                        RailField::Filter => this.apply(Action::Filter(side, text.clone())),
                        RailField::Path => this.suggestions = this.app.suggest(side, &text),
                    }
                    this.view.rail_input.text = text;
                }
                Some(Field::Find(id)) => {
                    let side = this.shown();
                    if this.app.folders.front(side).id == id && this.searching(id) {
                        this.refine_search(side, text);
                    }
                }
                Some(Field::Name(_)) => this.view.name_input.text = text,
                Some(Field::SettingsSearch) => {
                    if let Some(page) = &mut this.settings {
                        page.filter(text);
                    }
                }
                Some(Field::Preference) => {
                    if let Some(page) = &mut this.settings {
                        page.change(text);
                    }
                }
                Some(Field::Prompt) => this.view.prompt.text = text,
                Some(Field::Second) => this.view.second = text,
                None => return,
            }
            cx.notify();
        })
        .detach();
        cx.observe_window_activation(window, |this, w, cx| {
            if w.is_window_active() {
                this.apps.refresh();
                this.app.reload_hosts();
                this.app.retry_due(true);
                this.app.recheck_local();
            }
            cx.notify();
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
            entity.update(cx, Self::can_close).unwrap_or(true)
        });
        // A platform quit can arrive without a window close request. This
        // callback only runs while the window still exists and cannot prompt.
        cx.on_app_quit(|this, _| {
            if this.app.preferences.auto_update
                && this.app.updates.ready()
                && !this.app.quitting
                && !this.app.busy()
                && this.app.edits.is_empty()
                && let Err(err) = this.app.updates.install_on_close(true)
            {
                eprintln!("Couldn’t install the update. {err:#}");
            }
            std::future::ready(())
        })
        .detach();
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
        let mut view = View::new(app.preferences.tailnet, &app.preferences.kept);
        if app.updates.needs_install() {
            view.ask(Dialog::Install, String::new());
        }
        Self {
            app,
            view,
            focus,
            input,
            remember_login: None,
            login_choice: None,
            login_field: None,
            pdf_password: None,
            editing: None,
            palette,
            dark,
            layout: Layout::default(),
            placement: None,
            handoff: None,
            menu: None,
            navigation: Default::default(),
            settings: None,
            states: HashMap::new(),
            blank: Default::default(),
            #[cfg(target_os = "linux")]
            wayland: cx.compositor_name() == "Wayland",
            landing: HashMap::new(),
            pictures_wanted: Default::default(),
            text_lists: Default::default(),
            info: None,
            pending_browse: None,
            trash: None,
            dismissed_review: None,
            update_notice_until: None,
            comparison: Default::default(),
            choices: Default::default(),
            suggestions: None,
            matches: Default::default(),
            match_index: 0,
            text: None,
            chrome: Chrome::default(),
            resizing: None,
            column_drag: None,
            motion: motion::Motion::new(),
            first_tab: Default::default(),
            volumes: volumes::Volumes::new(cx),
            apps: Default::default(),
            wake: wake::Wake::default(),
        }
    }

    fn update_and_restart(&mut self) {
        if self.app.quitting || !self.app.updates.ready() {
            return;
        }
        if self.app.busy() || !self.app.edits.is_empty() {
            self.ask(Dialog::Quit { restart: true }, "");
        } else {
            self.dismiss();
            self.apply(Action::Quit { restart: true });
        }
    }

    // The system close button, window controls and confirmed quits all pass
    // through here. A cancelled prompt must never arm a later restart.
    fn can_close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.installing() {
            return false;
        }
        if self.app.busy() || (!self.app.quitting && !self.app.edits.is_empty()) {
            if !self.app.quitting {
                self.ask(Dialog::Quit { restart: false }, "");
                cx.notify();
            }
            return false;
        }
        let automatic = self.app.preferences.auto_update;
        match self.app.updates.install_on_close(automatic) {
            Ok(Some(exe)) => {
                // GPUI polls quit futures after dropping the window, so the
                // replacement can recover the flushed tabs and transfer queue.
                gpui::App::on_app_quit(cx, move |_| {
                    let exe = exe.clone();
                    async move {
                        if let Err(err) = crate::model::updates::restart(exe) {
                            eprintln!("Couldn’t restart Elsewhere. {err}");
                        }
                    }
                })
                .detach();
            }
            Ok(None) => {}
            Err(err) if self.app.updates.restart => {
                self.app.updates.restart = false;
                self.app.quitting = false;
                self.app
                    .notice(format!("Couldn’t install the update. {err}"));
                return false;
            }
            Err(err) => eprintln!("Couldn’t install the update. {err:#}"),
        }
        true
    }

    fn ask(&mut self, dialog: Dialog, prompt: impl Into<String>) {
        self.dismiss();
        self.navigation = Default::default();
        self.view.ask(dialog, prompt.into())
    }

    fn installing(&self) -> bool {
        self.app.updates.setup() == Some(crate::model::updates::Setup::Copying)
    }

    fn dismiss(&mut self) {
        if self.installing() && matches!(self.view.dialog, Some(Dialog::Install)) {
            return;
        }
        self.info = None;
        if matches!(
            self.view.dialog,
            Some(Dialog::Preview(..) | Dialog::Versions(..))
        ) {
            self.pdf_password = None;
            self.app.close_preview();
        }
        self.view.dialog = None;
        self.menu = None;
    }

    fn open_menu(&mut self, menu: Menu, at: Point<Pixels>) {
        self.apps.close_menu();
        self.navigation = Default::default();
        if matches!(menu, Menu::Protocols) {
            self.navigation
                .select(0, connect::form::Service::ALL[0].name().into(), 0)
        }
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
            area.child(
                label(hint)
                    .ml(px(Input::HINT_INSET))
                    .text_color(self.palette.ink_2),
            )
        } else {
            area.child(label(value.to_owned()))
        }
    }

    fn comparing(&self) -> bool {
        self.placement.is_none() && self.app.comparison.is_open()
    }

    /// The width `text` takes in the standard folder and picker font.
    fn wide(&self, text: &str, weight: FontWeight) -> f32 {
        match &self.text {
            Some(system) => kit::measure(system, text, 13., weight).ceil(),
            None => text.chars().count() as f32 * 7.2,
        }
    }

    /// The pane on show when the window has room for only one.
    fn shown(&self) -> PaneId {
        self.app.folders.active
    }

    fn visible(&self, side: PaneId) -> bool {
        self.settings.is_none() && self.layout.panes.iter().any(|(id, _)| *id == side)
    }

    /// Pick the topmost field together with its text, focus request and hint.
    fn active_input(&mut self) -> Option<state::ActiveInput<'_>> {
        if self.menu.is_some() {
            return None;
        }
        let comparing = self.comparing();
        let rail = self.view.rail.filter(|&(side, _)| self.visible(side));
        let v = &mut self.view;
        if let Some(dialog) = &v.dialog {
            let hint = match dialog {
                Dialog::Transfer(id)
                    if matches!(self.app.jobs.find(*id)?.1.status, Status::Conflict(_)) =>
                {
                    "Name"
                }
                Dialog::Rename(_) if v.on_second => {
                    return Some((
                        Field::Second,
                        &v.second,
                        &mut v.prompt.focus,
                        "Replace with",
                    ));
                }
                Dialog::Rename(_) => "Part of each name",
                Dialog::SiteAddress(_) => "Server address",
                Dialog::SiteName(..) => "Site name",
                Dialog::Pin => "Pair name",
                _ => return None,
            };
            return Some(v.prompt.input(Field::Prompt, hint));
        }
        if v.transfers && !v.shelf {
            return None;
        }
        if let Some(page) = &mut self.settings {
            return page.input();
        }
        if self.placement.as_ref().is_some_and(|p| !p.dragging()) {
            return Some((
                Field::Placement,
                "",
                &mut v.focus_address,
                connect::ADDRESS_HINT,
            ));
        }
        if comparing {
            return None;
        }
        if let Some(naming) = &v.naming
            && self.app.folders.is_front(naming.tab)
        {
            return Some(v.name_input.input(Field::Name(naming.tab), "Name"));
        }
        if let Some((side, field)) = rail {
            return Some(v.rail_input.input(Field::Rail(side, field), field.hint()));
        }
        let tab = self.app.folders.front(self.app.folders.active);
        if let Some(search) = self.app.search.as_ref().filter(|s| s.tab == tab.id) {
            return Some((
                Field::Find(tab.id),
                &search.query,
                &mut v.focus_find,
                workspace::FIND_HINT,
            ));
        }
        (self.app.stage(tab.id) == Stage::Asking).then_some((
            Field::Address(tab.id),
            &tab.ask.address,
            &mut v.focus_address,
            connect::ADDRESS_HINT,
        ))
    }

    fn sync_input(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.view.dialog, Some(Dialog::Server(_))) {
            self.editing = None;
            return;
        }
        let previous = self.editing.take();
        let editor = self.input.read(cx);
        let recolor = editor.palette.ink != self.palette.ink;
        let Some((field, value, request, hint)) = self.active_input() else {
            if previous.is_some() {
                self.suggestions = None;
            }
            if previous.is_some() || !self.focus.is_focused(w) {
                self.focus.focus(w, cx);
            }
            return;
        };
        let request = std::mem::take(request);
        let changed = previous != Some(field);
        let reset = changed || request != Focus::Leave || value != editor.value;
        let update = (reset || recolor).then(|| value.to_owned());
        if changed {
            self.suggestions = None;
        }
        self.editing = Some(field);
        if let Some(value) = update {
            self.input.update(cx, |editor, cx| {
                editor.hint = hint;
                editor.palette = self.palette;
                if reset {
                    let select = request == Focus::TakeAndSelect;
                    editor.reset(&value, select, w, cx);
                    // Leave the file extension out of the initial selection.
                    if select
                        && matches!(field, Field::Name(_))
                        && let Some(stem) = value.rfind('.').filter(|&at| at > 0)
                    {
                        editor.select(0..stem, cx);
                    }
                } else {
                    cx.notify()
                }
            });
        }
    }
}

impl Framed for Desktop {
    fn chrome(&mut self) -> &mut Chrome {
        &mut self.chrome
    }

    fn close(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.can_close(cx) {
            w.remove_window()
        }
    }
}

impl Render for Desktop {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.app.quitting && self.can_close(cx) {
            w.remove_window();
        }
        self.dark = self.app.preferences.dark.unwrap_or_else(|| system_dark(w));
        self.palette = Palette::of(self.dark);
        self.text = Some(w.text_system().clone());
        self.chrome.read(w);
        self.arrange(w, cx);
        if self.app.search.as_ref().is_some_and(|s| {
            !self
                .app
                .folders
                .tab(s.tab)
                .is_some_and(|t| t.shows(&s.root))
                || self.app.stage(s.tab) != Stage::Open
                || self.comparing()
        }) {
            self.app.search = None;
        }
        self.update_chooser(cx);
        // Keep one consistent Trash listing while paging, then release it.
        if matches!(self.menu, Some((Menu::Trash(_), _))) && !self.app.changes.busy() {
            self.trash.get_or_insert_with(|| self.app.trash_items());
        } else {
            self.trash = None;
        }
        // A live listing must never move a menu target, inline editor or drop target.
        let hold = self.menu.is_some() || self.view.naming.is_some() || cx.has_active_drag();
        let browsing = self.settings.is_none() && !self.comparing();
        self.app.observe_folders(
            self.layout.panes.iter().filter(|_| browsing).map(|p| p.0),
            w.is_window_active(),
            hold,
            self.volumes.ejecting.as_deref(),
        );
        self.land();
        self.choices
            .retain(|id, _| self.app.folders.tab(*id).is_some());
        self.states
            .retain(|id, _| self.app.folders.tab(*id).is_some());
        for side in self.app.folders.panes() {
            let tab = self.app.folders.front(side);
            let id = tab.id;
            let ghosts = if tab.folder.scroll_to.is_some() {
                explorer::view::Host::ghosts(self, id)
            } else {
                Vec::new()
            };
            self.states
                .entry(id)
                .or_default()
                .follow(&mut self.app.folders.front_mut(side).folder, ghosts);
        }
        match self.shown_login() {
            Some(id) => {
                self.pdf_password = None;
                self.sync_login(id, w, cx);
            }
            None => {
                self.login_field = None;
                self.login_choice = None;
                if !self.sync_pdf_password(w, cx) {
                    self.sync_input(w, cx);
                }
            }
        }
        // Rows are drawn after this returns, so what they wanted is collected once the
        // frame is done.
        let entity = cx.entity();
        w.on_next_frame(move |_, cx| {
            entity.update(cx, |this, cx| {
                this.resolve_apps(cx);
                for path in this.pictures_wanted.take() {
                    this.app.want_picture(path);
                }
            });
        });
        if let Some(tab) = self.pending_browse.take() {
            self.browse_folder(tab, cx);
        }
        self.update_motion(w, cx);
        let p = self.palette;
        let mut root = base(p)
            // Active menu items and grid cells need a focused ancestor
            // in the accessibility tree as well as in GPUI's key dispatch.
            .id("desktop")
            .role(Role::Group)
            .aria_label("Elsewhere")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_modifiers_changed(cx.listener(Self::shortcut_modifiers))
            .on_drag_move(cx.listener(Self::drag_pane))
            .on_drag_move(|e: &DragMoveEvent<ExternalPaths>, w, cx| {
                // GPUI translates native file drags after deciding whether
                // keyboard input suppresses hover. A drop needs a hovered
                // target even if the pointer came straight from another app.
                if w.last_input_was_keyboard() {
                    let motion = e.event.clone();
                    w.defer(cx, move |w, cx| {
                        if cx.has_active_drag() && w.last_input_was_keyboard() {
                            w.dispatch_event(PlatformInput::MouseMove(motion), cx);
                        }
                    });
                }
            })
            .on_drop(cx.listener(Self::drop_pane))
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
                } else if let Some(drag) = this.resizing
                    && e.dragging()
                {
                    let fraction = drag.fraction(e.position.x.into(), e.position.y.into());
                    this.resize(drag.pane, fraction);
                    cx.notify();
                } else {
                    this.column_drag = None;
                    this.resizing = None;
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    this.column_drag = None;
                    this.resizing = None;
                    this.chrome.released()
                }),
            );
        root = root
            .bg(p.back)
            .child(self.workspace(w, cx))
            .children(self.completions(cx));
        if self.chrome.resizable_edges() {
            root = root.children(kit::window::edges(cx));
        }
        if self.view.transfers && !self.view.shelf {
            root = root.child(self.transfers_popover(cx));
        }
        // The tint can finish receding after dismissal. Only the live modal
        // intercepts input, so closing never holds the next interaction hostage.
        let shade = self.motion.veil();
        if shade > 0. {
            let mut ink = rgba(if self.dark { 0x00000066 } else { 0x25151738 });
            ink.a *= shade;
            root = root.child(div().absolute().inset_0().bg(ink));
        }
        if let Some(challenge) = self.app.stray_login() {
            root = root.child(self.stray_sign_in(challenge, cx));
        } else if let Some(dialog) = self.view.dialog.clone() {
            root = root.child(self.sheet(dialog, cx));
        }
        if let Some((menu, point)) = self.menu {
            root = root.child(self.popup(menu, point, cx));
        }
        root.children(self.notices(w, cx))
    }
}
