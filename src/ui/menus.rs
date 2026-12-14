//! The menus. Each has one scope: a file, a folder, several things, the folder in front,
//! its order, a tab, or both folders. Anything that is on or off carries a tick box.
mod files;
mod navigation;
mod panes;
mod places;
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
use crate::model::{Batch, Place};
use connect::form::{ServerForm, Service};
use engine::transfer::Node;
use explorer::{
    Kind, Location,
    folder::{Column, Mode},
};
use kit::caps;

/// A menu being put together, one line at a time.
pub(super) struct MenuList<'a, 'b> {
    pub list: Div,
    cx: &'a Context<'b, Desktop>,
    p: Palette,
    active: Option<navigation::Selection>,
    commands: Vec<Command>,
    rows: usize,
}

impl<'a, 'b> MenuList<'a, 'b> {
    pub fn new(cx: &'a Context<'b, Desktop>, p: Palette, navigation: &Navigation) -> Self {
        Self {
            list: col(),
            cx,
            p,
            rows: 0,
            commands: Vec::new(),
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
                .when(!under.is_empty(), |c| c.child(detail(under, self.p.ink_3))),
        );
    }

    /// One thing a menu can do, as a line: finish it with [`MenuList::add`]. Removing for
    /// good is written in the ink of danger; `soft` among the keys says it can be undone.
    pub fn item(&mut self, icon: Icon, name: impl Into<SharedString>, shortcut: &str) -> kit::Line {
        let p = self.p;
        let danger = icon == Icon::Trash && !shortcut.contains("soft");
        let keys = shortcut.replace("soft", "");
        let line = kit::line(p)
            .glyph(icon, if danger { p.danger } else { p.ink_2 })
            .name(name);
        let line = if danger { line.ink(p.danger) } else { line };
        if keys.trim().is_empty() {
            line
        } else {
            line.trail(caps(&keys, p))
        }
    }

    /// An explicit transfer always names its destination.
    pub fn send(&mut self, icon: Icon, name: impl Into<SharedString>, action: Action) {
        let item = self.item(icon, name, "Ctrl ↵").strong(true);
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
        let run = Rc::new(run);
        let name = line.title().clone();
        let active = self.register(name.clone(), run.clone());
        let row = line
            .raised()
            .current(active)
            .into_row()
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
            }));
        self.push(row)
    }

    pub fn appearance(
        &mut self,
        text: &'static str,
        mode: Option<bool>,
        on: bool,
    ) -> Stateful<Div> {
        let run = Rc::new(
            move |d: &mut Desktop, _: &mut Window, _: &mut Context<Desktop>| {
                d.app.preferences.dark = mode;
                d.app.preferences.save()
            },
        );
        let active = self.register(text.into(), run.clone());
        button(text, self.p)
            .id(text)
            .role(Role::RadioButton)
            .aria_label(text)
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .when(on, |r| r.bg(self.p.raised_hover).font_weight(STRONG))
            .when(active, |r| {
                kit::ring(r, self.p.focus).aria_active_descendant()
            })
            .cursor_pointer()
            .on_click(self.cx.listener(move |d, _, w, cx| {
                run(d, w, cx);
                cx.notify()
            }))
    }

    pub fn action(&mut self, icon: Icon, name: impl Into<SharedString>, keys: &str, a: Action) {
        let item = self.item(icon, name, keys);
        self.add(item, move |d| d.apply(a.clone()))
    }

    pub fn run(
        &mut self,
        icon: Icon,
        name: impl Into<SharedString>,
        keys: &str,
        f: impl Fn(&mut Desktop) + 'static,
    ) {
        let item = self.item(icon, name, keys);
        self.add(item, f)
    }

    pub fn ask(
        &mut self,
        icon: Icon,
        name: &'static str,
        keys: &str,
        dialog: Dialog,
        prompt: String,
    ) {
        let item = self.item(icon, name, keys);
        self.add(item, move |d| d.ask(dialog.clone(), prompt.clone()))
    }

    pub fn copy(&mut self, name: &'static str, keys: &str, value: String) {
        let item = self.item(Icon::Copy, name, keys);
        self.command(item, None, move |d, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
            d.menu = None
        })
    }

    pub fn auto_upload(&mut self, on: bool) {
        self.toggle("Upload remote files on save", "", on, |d| {
            d.app.toggle_auto_upload()
        });
    }

    /// Something that is on or off. The menu stays open, so several can be changed.
    pub fn toggle(
        &mut self,
        name: impl Into<SharedString>,
        keys: &str,
        on: bool,
        f: impl Fn(&mut Desktop) + 'static,
    ) {
        let p = self.p;
        let line = kit::line(p).icon(tick(on, false, p)).name(name);
        let line = if keys.is_empty() {
            line
        } else {
            line.trail(caps(keys, p))
        };
        self.command(line, Some(on), move |d, _, _| f(d));
    }
}

/// How wide a menu is.
fn width_of(menu: Menu) -> f32 {
    match menu {
        Menu::Protocols => 174.,
        Menu::Tabs(_) | Menu::Beside(..) | Menu::Past(_) | Menu::Order(_) | Menu::View(_) => 232.,
        _ => 262.,
    }
}

impl Desktop {
    fn menu_items<'a, 'b>(&self, menu: Menu, cx: &'a Context<'b, Self>) -> MenuList<'a, 'b> {
        let p = self.palette;
        let app = &self.app;
        let mut m = MenuList::new(cx, p, &self.navigation);
        match menu {
            Menu::Workspace(side) => self.workspace_menu(&mut m, side),
            Menu::Panes(side) => self.pane_menu(&mut m, side),
            Menu::Destination(tab) => self.destination_menu(&mut m, tab),
            Menu::Review(id) => self.review_menu(&mut m, id),
            Menu::Transfers => {
                m.action(
                    Icon::Close,
                    "Stop everything that is crossing",
                    "",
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
            Menu::Ancestors(side) => self.ancestors_menu(&mut m, side),
            Menu::SavedEdit(id) => self.saved_edit_menu(&mut m, id),
            Menu::Beside(side, step) => self.beside_menu(&mut m, side, step),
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
                        "",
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
                    m.toggle(name, "", pane.column == column, move |d| {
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
                m.toggle(up, "", !pane.descending, move |d| {
                    d.apply(Action::Descending(side, false))
                });
                m.toggle(down, "", pane.descending, move |d| {
                    d.apply(Action::Descending(side, true))
                });
            }
            Menu::Pair => self.pair_menu(&mut m),
            Menu::RemovePair(i) => {
                if let Some(pair) = app.book.pairs.get(i) {
                    m.action(
                        Icon::Bookmark,
                        "Forget this pair",
                        "",
                        Action::Forget(pair.clone()),
                    )
                }
            }
            Menu::File(side, row) => self.file_menu(&mut m, side, row),
            Menu::View(side) => self.view_menu(&mut m, side),
            Menu::More(side) => self.more_menu(&mut m, side),
            Menu::Folder(side) => self.folder_menu(&mut m, side),
        }
        m
    }

    pub(super) fn popup(&self, menu: Menu, pos: Point<Pixels>, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let width = width_of(menu);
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
        let x = (f32::from(pos.x) - if rightward { width - 20. } else { 12. })
            .clamp(left + 8., (right - width - 8.).max(left + 8.));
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
                        Menu::Workspace(_) => "Workspace",
                        Menu::Panes(_) => "Panes",
                        Menu::Destination(_) => "Send to",
                        Menu::Review(_) => "Review transfer",
                        Menu::SavedEdit(_) => "Review saved edit",
                        Menu::Ancestors(_) => "Enclosing folders",
                        Menu::Transfers => "Transfers",
                        Menu::Protocols => "Protocol",
                        Menu::Tab(_) => "Tab",
                        Menu::Tabs(_) => "Other tabs",
                        Menu::View(_) => "View",
                        Menu::More(_) => "More actions",
                        Menu::Folder(_) => "Folder",
                        Menu::File(..) => "Selection",
                        Menu::Pair => "Both folders",
                        Menu::RemovePair(_) => "Remove folder pair",
                        Menu::Beside(..) => "Nearby folders",
                        Menu::Past(_) => "History",
                        Menu::Order(_) => "Sort by",
                    })
                    .track_scroll(&self.navigation.scroll)
                    .max_h(px(
                        (self.layout.height - edge - 10. - 2. * metric::INSET).max(80.)
                    ))
                    .overflow_y_scroll(),
            )
            .on_mouse_down_out(cx.listener(|d, _, _, cx| {
                d.menu = None;
                cx.notify()
            }));
        div()
            .absolute()
            .inset_0()
            .occlude()
            .child(popover("context-menu", popup, below, edge))
    }
}
