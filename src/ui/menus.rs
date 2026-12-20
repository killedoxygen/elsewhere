//! The menus. Each has one scope: a file, a folder, several things, the folder in front,
//! its order, a tab, or both folders. Anything that is on or off carries a tick box.
mod files;
mod navigation;
mod open_with;
mod panes;
mod places;
mod trash;
mod workspace;
pub(super) use navigation::Navigation;
use std::rc::Rc;
type Handler = Rc<dyn Fn(&mut Desktop, &mut Window, &mut Context<Desktop>)>;
struct Command {
    selected: bool,
    name: SharedString,
    row: usize,
    run: Handler,
}

use super::*;
use crate::model::shortcuts::Bindings;
use crate::model::{Batch, Place};
use connect::form::{ServerForm, Service};
use engine::transfer::Node;
use explorer::{
    Kind, Location,
    folder::{Column, Mode},
};
use kit::caps;

/// A control with its own menu consumes the right click before its parent.
pub(super) trait ContextMenu: InteractiveElement {
    fn context_menu(self, menu: Menu, cx: &Context<Desktop>) -> Self {
        self.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |d, e: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                d.open_menu(menu, e.position);
                cx.notify();
            }),
        )
    }
}

impl<T: InteractiveElement> ContextMenu for T {}

/// A menu being put together, one line at a time.
pub(super) struct MenuList<'a, 'b> {
    pub list: Div,
    cx: &'a Context<'b, Desktop>,
    p: Palette,
    bindings: &'a Bindings,
    active: Option<navigation::Selection>,
    commands: Vec<Command>,
    submenu: Option<usize>,
    submenu_open: bool,
    rows: usize,
}

impl<'a, 'b> MenuList<'a, 'b> {
    pub fn new(
        cx: &'a Context<'b, Desktop>,
        p: Palette,
        navigation: &Navigation,
        bindings: &'a Bindings,
    ) -> Self {
        Self {
            list: col(),
            cx,
            p,
            bindings,
            rows: 0,
            commands: Vec::new(),
            submenu: None,
            submenu_open: false,
            active: navigation.active.clone(),
        }
    }

    pub fn push(&mut self, item: impl IntoElement) {
        self.rows += 1;
        self.list.extend([item.into_any_element()]);
    }

    /// A little air between two groups of a menu. Never a line.
    pub fn gap(&mut self) {
        self.push(div().h(px(6.)).flex_none());
    }

    pub fn heading(&mut self, text: impl Into<SharedString>) {
        self.push(kit::heading(text, self.p));
    }

    /// Words where items would be, when there are none to list.
    pub fn say(&mut self, text: impl Into<SharedString>) {
        self.push(detail(text, self.p.ink_3).px(px(8.)).pb(px(6.)));
    }

    /// The name of what a menu is about, with a quieter line under it.
    pub fn title(&mut self, name: impl Into<SharedString>, under: impl Into<SharedString>) {
        let under = under.into();
        self.push(
            col()
                .px(px(8.))
                .pt(px(5.))
                .pb(px(6.))
                .flex_none()
                .child(label(name).font_weight(STRONG))
                .when(!under.is_empty(), |c| {
                    c.child(detail(under, self.p.ink_3).text_ellipsis_middle())
                }),
        );
    }

    fn shortcut(&self, line: kit::Line, cmd: impl Into<Option<Cmd>>) -> kit::Line {
        match cmd.into() {
            Some(cmd) => line.trail(caps(self.bindings.keys(cmd), self.p)),
            None => line,
        }
    }

    /// One thing a menu can do. Finish it with [MenuList::add].
    fn item(&self, icon: Icon, name: impl Into<SharedString>) -> kit::Line {
        kit::line(self.p).glyph(icon, self.p.ink_2).name(name)
    }

    fn bound(&self, icon: Icon, name: impl Into<SharedString>, cmd: Cmd) -> kit::Line {
        self.shortcut(self.item(icon, name), cmd)
    }

    fn pane(&mut self, side: PaneId, cmd: Cmd, icon: Icon) {
        self.named_pane(side, cmd, icon, cmd.title())
    }

    fn named_pane(&mut self, side: PaneId, cmd: Cmd, icon: Icon, name: impl Into<SharedString>) {
        self.add(self.bound(icon, name, cmd), move |d| {
            let handled = d.pane_command(side, cmd);
            debug_assert!(handled, "Unhandled menu command {cmd:?}");
        });
    }

    /// Show the current shortcut while keeping the target captured by this menu.
    fn bound_action(
        &mut self,
        icon: Icon,
        name: impl Into<SharedString>,
        cmd: Cmd,
        action: Action,
    ) {
        let item = self.bound(icon, name, cmd).strong(cmd == Cmd::Send);
        self.add(item, move |d| d.apply(action.clone()))
    }

    pub fn add(&mut self, line: kit::Line, handler: impl Fn(&mut Desktop) + 'static) {
        self.command(line, None, move |d, _, _| {
            d.menu = None;
            handler(d)
        })
    }

    fn register(&mut self, name: SharedString, run: Handler) -> bool {
        let active = self
            .active
            .as_ref()
            .is_some_and(|s| s.matches(self.commands.len(), &name));
        self.commands.push(Command {
            selected: active,
            name,
            row: self.rows,
            run,
        });
        active
    }

    fn command(
        &mut self,
        line: kit::Line,
        checked: Option<bool>,
        run: impl Fn(&mut Desktop, &mut Window, &mut Context<Desktop>) + 'static,
    ) {
        let line = if self.submenu_open {
            line.still()
        } else {
            line
        };
        let row = self.command_row(
            line.title().clone(),
            checked,
            |active| line.raised().current(active).into_row(),
            run,
        );
        self.push(row)
    }

    fn command_row(
        &mut self,
        name: SharedString,
        checked: Option<bool>,
        face: impl FnOnce(bool) -> Div,
        run: impl Fn(&mut Desktop, &mut Window, &mut Context<Desktop>) + 'static,
    ) -> Stateful<Div> {
        let run = Rc::new(run);
        let active = self.register(name.clone(), run.clone());
        face(active)
            .id(("command", self.commands.len()))
            .role(if checked.is_some() {
                Role::MenuItemCheckBox
            } else {
                Role::MenuItem
            })
            .aria_label(name)
            .when_some(checked, |r, on| {
                r.aria_toggled(if on { Toggled::True } else { Toggled::False })
            })
            .when(active, |r| r.aria_active_descendant())
            .cursor_pointer()
            .on_click(self.cx.listener(move |d, _, w, cx| {
                cx.stop_propagation();
                run(d, w, cx);
                cx.notify()
            }))
    }

    fn action(&mut self, icon: Icon, name: impl Into<SharedString>, action: Action) {
        self.run(icon, name, move |d| d.apply(action.clone()))
    }

    fn run(
        &mut self,
        icon: Icon,
        name: impl Into<SharedString>,
        f: impl Fn(&mut Desktop) + 'static,
    ) {
        self.add(self.item(icon, name), f)
    }

    fn stop_comparing(&mut self) {
        let item = self
            .item(Icon::Close, "Stop comparing")
            .trail(caps("Esc", self.p));
        self.add(item, |d| d.apply(Action::CloseCompare))
    }

    fn copy(&mut self, name: &'static str, cmd: Option<Cmd>, value: String) {
        let item = self.shortcut(self.item(Icon::Copy, name), cmd);
        self.command(item, None, move |d, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
            d.menu = None
        })
    }

    pub fn auto_upload(&mut self, on: bool) {
        self.toggle("Upload remote files on save", None, on, |d| {
            d.app.toggle_auto_upload()
        });
    }

    /// Something that is on or off. The menu stays open, so several can be changed.
    pub fn toggle(
        &mut self,
        name: impl Into<SharedString>,
        cmd: Option<Cmd>,
        on: bool,
        f: impl Fn(&mut Desktop) + 'static,
    ) {
        let p = self.p;
        let line = kit::line(p).icon(tick(on, false, p)).name(name);
        self.command(self.shortcut(line, cmd), Some(on), move |d, _, _| f(d));
    }
}

/// How wide a menu is.
fn width_of(menu: Menu) -> f32 {
    match menu {
        Menu::Trash(_) => 370.,
        Menu::Protocols => 174.,
        Menu::Placement => 212.,
        Menu::Tabs(_) | Menu::Beside(_) | Menu::Past(_) | Menu::Order(_) | Menu::View(_) => 232.,
        _ => 262.,
    }
}

impl Desktop {
    fn menu_items<'a, 'b>(&'a self, menu: Menu, cx: &'a Context<'b, Self>) -> MenuList<'a, 'b> {
        let p = self.palette;
        let app = &self.app;
        let mut m = MenuList::new(cx, p, &self.navigation, &self.app.preferences.shortcuts);
        match menu {
            Menu::Trash(start) => self.trash_menu(&mut m, start),
            Menu::Workspace(side) => self.workspace_menu(&mut m, side),
            Menu::Panes(side) => self.pane_menu(&mut m, side),
            Menu::Placement => self.placement_menu(&mut m),
            Menu::Destination(tab) => self.destination_menu(&mut m, tab),
            Menu::Review(id) => self.review_menu(&mut m, id),
            Menu::Transfers => {
                m.action(
                    Icon::Close,
                    "Stop everything that is crossing",
                    Action::Batch(Batch::Cancel),
                );
            }
            Menu::Protocols => {
                for service in Service::ALL {
                    m.command(kit::line(p).name(service.name()), None, move |d, w, cx| {
                        ServerForm::open(service, d, w, cx)
                    });
                }
            }
            Menu::Tab(id) => self.tab_menu(&mut m, id),
            Menu::Tabs(side) => self.tabs_menu(&mut m, side),
            Menu::Navigate { side, include_back } => {
                self.navigation_menu(&mut m, side, include_back)
            }
            Menu::SavedEdit(id) => self.saved_edit_menu(&mut m, id),
            Menu::Beside(side) => self.beside_menu(&mut m, side),
            Menu::Past(side) => {
                let pane = app.pane(side);
                m.heading("Where this folder has been");
                let home = pane.home.label();
                let mut seen = Vec::new();
                for at in pane.back.iter().rev() {
                    if seen.contains(&at) || seen.len() == 12 {
                        continue;
                    }
                    seen.push(at);
                    m.action(
                        Icon::Clock,
                        words::paths::shorten(&at.label(), &home),
                        Action::Navigate(side, at.clone()),
                    );
                }
                if seen.is_empty() {
                    m.say("Nowhere else yet.");
                }
            }
            Menu::Order(side) => {
                let pane = app.pane(side);
                for (column, name) in [
                    (Column::Name, "Name"),
                    (Column::Size, "Size"),
                    (Column::Modified, "Modified"),
                    (Column::Kind, "Kind"),
                ] {
                    m.toggle(name, None, pane.column == column, move |d| {
                        if d.app.pane(side).column != column {
                            d.apply(Action::Sort(side, column))
                        }
                    });
                }
                m.gap();
                let (up, down) = match pane.column {
                    Column::Size => ("Smallest first", "Largest first"),
                    Column::Modified => ("Oldest first", "Newest first"),
                    _ => ("A to Z", "Z to A"),
                };
                m.toggle(up, None, !pane.descending, move |d| {
                    d.apply(Action::Descending(side, false))
                });
                m.toggle(down, None, pane.descending, move |d| {
                    d.apply(Action::Descending(side, true))
                });
            }
            Menu::Pair => self.pair_menu(&mut m),
            Menu::Pin(i) => {
                if let Some(node) = app.preferences.pins().nth(i) {
                    self.bookmark_command(&mut m, node);
                }
            }
            Menu::RemovePair(i) => {
                if let Some(pair) = app.book.pairs.get(i) {
                    m.action(
                        Icon::Bookmark,
                        "Forget this pair",
                        Action::Forget(pair.clone()),
                    )
                }
            }
            Menu::File(side, row) => {
                if self.apps.chooser.is_some() {
                    m.submenu_open = true;
                    m.active = None;
                }
                self.file_menu(&mut m, side, row)
            }
            Menu::View(side) => self.view_menu(&mut m, side),
            Menu::More(side) => self.more_menu(&mut m, side),
            Menu::Folder(side) => self.folder_menu(&mut m, side),
        }
        m
    }

    pub(super) fn popup(&self, menu: Menu, pos: Point<Pixels>, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let width = width_of(menu).min(self.layout.width - 16.);
        let m = self.menu_items(menu, cx);
        let rightward = matches!(
            menu,
            Menu::Folder(_)
                | Menu::More(_)
                | Menu::View(_)
                | Menu::Tabs(_)
                | Menu::Transfers
                | Menu::Panes(_)
                | Menu::Destination(_)
        );
        // A right-click on + can be near the left edge of a remote pane.
        // Keep the menu over the pane its commands will actually change.
        let (left, right) = match menu {
            Menu::More(side) | Menu::View(side) | Menu::Panes(side) | Menu::Tabs(side) => {
                let area = self.layout.rect(side);
                (area.x, area.x + area.width)
            }
            _ => (0., self.layout.width),
        };
        let x = f32::from(pos.x) - if rightward { width - 20. } else { 12. };
        let (x, width) = if m.submenu.is_some() {
            open_with::fit(x, width, self.layout.width)
        } else {
            (
                x.clamp(left + 8., (right - width - 8.).max(left + 8.)),
                width,
            )
        };
        let y = f32::from(pos.y);
        let below = y < self.layout.height * 0.52;
        let edge = if y < 40. {
            42.
        } else if below {
            y + 4.
        } else {
            self.layout.height - y + 5.
        };
        // Keep the curved inset outside the scrollport, even midway through a row.
        let popup = surface(p, kit::Layer::Popover)
            .p(px(metric::INSET))
            .absolute()
            .left(px(x))
            .w(px(width))
            .child(
                m.list
                    .id("menu-items")
                    .role(Role::Menu)
                    .aria_label(match menu {
                        Menu::Trash(_) => "Trash",
                        Menu::Workspace(_) => "Workspace",
                        Menu::Panes(_) => "Panes",
                        Menu::Placement => "Place pane",
                        Menu::Destination(_) => "Send to",
                        Menu::Review(_) => "Review transfer",
                        Menu::SavedEdit(_) => "Review saved edit",
                        Menu::Navigate { .. } => "Folder navigation",
                        Menu::Transfers => "Transfers",
                        Menu::Protocols => "Protocol",
                        Menu::Tab(_) => "Tab",
                        Menu::Tabs(_) => "Other tabs",
                        Menu::View(_) => "View",
                        Menu::More(_) => "More actions",
                        Menu::Folder(_) => "Folder",
                        Menu::File(..) => "Selection",
                        Menu::Pair => "Both folders",
                        Menu::Pin(_) => "Pinned folder",
                        Menu::RemovePair(_) => "Remove folder pair",
                        Menu::Beside(_) => "Nearby folders",
                        Menu::Past(_) => "History",
                        Menu::Order(_) => "Sort by",
                    })
                    .track_scroll(&self.navigation.scroll)
                    .max_h(px(
                        (self.layout.height - edge - 10. - 2. * metric::INSET).max(80.)
                    ))
                    .overflow_y_scroll(),
            )
            .when(m.submenu_open, |popup| {
                popup
                    .on_mouse_move(cx.listener(Self::aim_at_apps))
                    .on_scroll(cx.listener(|d, _, _, cx| {
                        d.close_chooser();
                        cx.notify();
                    }))
            })
            .on_mouse_down_out(cx.listener(|d, e: &MouseDownEvent, _, cx| {
                if d.apps
                    .chooser
                    .as_ref()
                    .is_some_and(|c| c.bounds().contains(&e.position))
                {
                    return;
                }
                d.menu = None;
                cx.notify()
            }));
        div()
            .absolute()
            .inset_0()
            .occlude()
            .child(popover("context-menu", popup, below, edge))
            .when_some(self.apps.chooser.as_ref(), |overlay, chooser| {
                overlay
                    .on_mouse_move(cx.listener(Self::aim_at_apps))
                    .child(self.applications_popup(chooser, width, cx))
            })
    }
}
