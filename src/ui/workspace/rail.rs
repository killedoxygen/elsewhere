//! All rails share one centre line for controls, tab labels and fields.
//! All measurements include the actual margin of each non-shrinking control.
mod front;
mod plan;
mod tools;

use super::*;
use crate::model::{Place, Tab};
use kit::{
    PLAIN, mix,
    window::{BUTTONS, LIGHTS},
};

pub(in crate::ui) const RAIL: f32 = metric::TOOLBAR;
const FACE: f32 = metric::CONTROL;
const GAP: f32 = 7.;
const EDGE: f32 = 8.;
/// Keep the far pane within reach even if the current pane has many tabs.
const OTHER: f32 = 96.;
pub(super) const LIFT: f32 = (RAIL - FACE) / 2.;
/// What a tab behind says when something in it is waiting for an answer.
const ASKING: &str = "Sign in";

/// Menus cover rail hints, but the buttons still need their accessible names.
trait RailHint: Hint + FluentBuilder {
    fn rail_hint<T: Into<SharedString>>(self, d: &Desktop, text: impl FnOnce() -> T) -> Self {
        self.when(d.menu.is_none(), |button| button.hint(text(), d.palette))
    }
}

impl RailHint for Stateful<Div> {}

/// Only the small folded mark uses the destination colour. The tab
/// under keyboard focus has the strongest fill, regardless of its host.
#[derive(Clone, Copy)]
struct Tone {
    fill: Rgba,
    ink: Rgba,
}

impl Tone {
    fn of(focused: bool, p: Palette) -> Self {
        Self {
            fill: if focused {
                mix(p.pill, p.ink, 0.055)
            } else {
                p.hover
            },
            ink: if focused { p.ink } else { p.ink_2 },
        }
    }
}

/// Something on the rail beside the tabs, with the width it takes.
struct Piece {
    width: f32,
    element: AnyElement,
}

impl Piece {
    fn new(width: f32, element: impl IntoElement) -> Self {
        Self {
            width,
            element: element.into_any_element(),
        }
    }

    fn space(width: f32) -> Self {
        Self::new(width, div().w(px(width)).flex_none())
    }
}

fn tab_frame(id: TabId, width: f32, cx: &Context<Desktop>) -> Div {
    row()
        .relative()
        .flex_none()
        .overflow_hidden()
        .mb(px(LIFT))
        .w(px(width))
        .h(px(FACE))
        .rounded(px(FACE / 2.))
        .on_mouse_down(
            MouseButton::Middle,
            cx.listener(move |d, _, _, cx| {
                cx.stop_propagation();
                d.apply(Action::CloseTab(id));
                cx.notify()
            }),
        )
}

impl Desktop {
    /// Connection tabs, background tabs and the menu share the same title.
    pub(in crate::ui) fn tab_name(&self, tab: &Tab) -> String {
        match &tab.place {
            Place::Here => front::folder_name(tab),
            Place::Asking => "New tab".to_owned(),
            Place::Host(host) => {
                let name = words::paths::host_label(&self.app.book, host);
                if tab.folder.path == tab.folder.home {
                    name
                } else {
                    format!("{name}  {}", front::folder_name(tab))
                }
            }
        }
    }

    /// What stands on a rail before its tabs: the lights on macOS, the button that brings
    /// the shelf back, or a small inset beside the divider.
    fn rail_start(&self, first: bool, cx: &Context<Self>) -> Vec<Piece> {
        let p = self.palette;
        let l = &self.layout;
        let mac = cfg!(target_os = "macos");
        let mut pieces = Vec::new();
        if !first {
            pieces.push(Piece::space(EDGE));
        } else if l.shelf > 0. {
            // Reserve the rest of the toggle's space while the shelf is narrower
            // than the button (and the system window controls on macOS). Once it is
            // wider, keep the same inset from its edge as beside any divider.
            let lead = if mac { LIGHTS } else { 8. };
            let rest = lead + metric::CONTROL + 6. - l.shelf;
            pieces.push(Piece::space(rest.max(EDGE)));
        } else {
            if mac {
                pieces.push(Piece::space(LIGHTS));
            }
            if l.width >= metric::SIDEBAR_FROM {
                let lead = if mac { 0. } else { 8. };
                pieces.push(Piece::new(
                    lead + metric::CONTROL + 6.,
                    control(Icon::Sidebar, p)
                        .ml(px(lead))
                        .mr(px(6.))
                        .mb(px(LIFT))
                        .tap("show-shelf", cx, Desktop::toggle_shelf)
                        .button_label("Show sidebar")
                        .rail_hint(self, || self.keys("Show sidebar", Cmd::Shelf)),
                ));
            } else if !mac {
                pieces.push(Piece::space(8.));
            }
        }
        pieces
    }

    pub(super) fn rail(&mut self, side: PaneId, rect: Rect, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let l = &self.layout;
        let app = &self.app;
        let front = app.folders.front(side);
        let id = front.id;
        let listing = !matches!(front.place, Place::Asking);
        let rail = self
            .view
            .rail
            .filter(|&(pane, _)| pane == side && listing && !self.comparing());
        let editing = rail.is_some();
        let width = rect.width;
        let tone = Tone::of(app.folders.active == side, p);
        let mut start = self.rail_start(rect.y == 0. && rect.x == l.shelf, cx);
        let tools = tools::Tools::new(self, side, rect, editing);
        start.push(self.navigation(&tools, cx));
        let mut trailing_peer = None;
        // The far pane is a permanent drop target, even when the remaining
        // background tabs have to go in the overflow menu.
        if l.compact
            && let Some(peer) = app.folders.other(side)
        {
            let piece = Piece::new(
                OTHER,
                self.back_tab(app.folders.front(peer), OTHER, true, cx),
            );
            if app.folders.side(side) == Side::Right {
                start.push(piece);
            } else {
                trailing_peer = Some(piece);
            }
        }
        let fixed: f32 = start
            .iter()
            .chain(&trailing_peer)
            .map(|piece| piece.width)
            .sum();
        let room = (width - fixed - tools.width()).max(0.);
        let mut bar = row()
            .relative()
            .w(px(width))
            .overflow_hidden()
            .h(px(RAIL))
            .flex_none()
            .items_end()
            .children(start.into_iter().map(|piece| piece.element));
        let Some(at) = app.folders.front_index(side) else {
            return tools.finish(self, bar, room, cx);
        };

        let first = self.first_tab.entry(side).or_default();
        let plan = plan::plan(room, app.folders.count(side), at, *first);
        *first = plan.first;
        let mut group = row().flex_none().items_end().gap(px(plan::BETWEEN));
        for tab in app.folders.stack(side).skip(plan.first).take(plan.visible) {
            if tab.id != id {
                group = group.child(self.back_tab(tab, plan.width, false, cx));
                continue;
            }
            let tab = tab_frame(id, plan.width, cx)
                .bg(tone.fill)
                .text_color(tone.ink);
            let tab = if let Some((_, field)) = rail {
                self.tab_field(tab, side, field, plan.width, tone, cx)
            } else {
                self.tab_path(tab, side, plan.width, tone, cx)
            };
            let tab = tab.when(self.accepts_drop(id) && !editing, |face| {
                view::receive(
                    face,
                    id,
                    view::Destination::Folder,
                    move |s| s.bg(mix(tone.fill, tone.ink, 0.18)),
                    cx,
                )
            });
            group = group.child(tab);
        }
        bar = bar.child(group);
        if plan.hidden > 0 {
            bar = bar.child(
                self.menu_button(
                    control(Icon::ChevronDown, p),
                    ("more-tabs", side.0),
                    Menu::Tabs(side),
                    cx,
                )
                .mb(px(LIFT))
                .mr(px(plan::MORE - metric::CONTROL))
                .button_label("Other tabs")
                .rail_hint(self, || {
                    kit::format::count(plan.hidden, "more folder", "more folders")
                }),
            );
        }
        if let Some(peer) = trailing_peer {
            bar = bar.child(peer.element);
        }
        if plan.add {
            bar = bar.child(self.add_tab(side, cx));
        }
        tools.finish(self, bar, plan.free, cx)
    }

    /// One tab standing behind the front one.
    fn back_tab(&self, tab: &Tab, width: f32, peer: bool, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let id = tab.id;
        let name = self.tab_name(tab);
        let node = tab.node();
        let arriving = node
            .as_ref()
            .and_then(|node| words::jobs::arriving(&self.app.jobs, node));
        let mut face = tab_frame(id, width, cx)
            .text_color(p.ink_3)
            .hover(move |s| s.bg(p.hover).text_color(p.ink));
        if let Some(share) = arriving {
            face = face.child(kit::progress_fill(
                id,
                share,
                mix(p.surface, p.accent_fill, 0.34),
                self.app.preferences.reduce_motion,
            ));
        }
        let status = if self.app.login(id).is_some() {
            Some(ASKING.to_owned())
        } else {
            arriving.filter(|_| !peer && width >= 140.).map(percent)
        };
        let title = self.tab_title(tab, width, peer, status);
        // Rows let go on a tab are sent to its folder without bringing it forward.
        let lit = mix(p.surface, p.accent_fill, 0.34);
        let face = face.when(self.accepts_drop(id), |face| {
            view::receive(face, id, view::Destination::Folder, move |s| s.bg(lit), cx)
        });
        face.child(
            title
                .action(("behind", id), cx, Action::Bring(id))
                .rail_hint(self, || {
                    node.as_ref().map_or_else(
                        || name.clone(),
                        |node| words::paths::sentence(&self.app, node),
                    )
                })
                .button_label(if tab.place == Place::Asking {
                    "Switch to new tab".to_owned()
                } else {
                    name
                }),
        )
        .when(!peer, |face| {
            face.child(self.close_button(tab, Tone::of(false, p), cx))
        })
        .id(("back-tab", id))
        .context_menu(Menu::Tab(id), cx)
    }

    /// Turn a side's tab into a field holding its path, written from home where it can be.
    pub(in crate::ui) fn open_path(&mut self, side: PaneId) {
        self.close_search(side);
        let pane = self.app.pane(side);
        let path = words::paths::shorten(&pane.path.label(), &pane.home.label());
        self.app.folders.focus(side);
        self.view.edit_rail(side, RailField::Path, path);
    }

    /// Show or put away the shelf, and remember the choice.
    pub(in crate::ui) fn toggle_shelf(&mut self) {
        if let Some(page) = &mut self.settings {
            if self.layout.width >= settings::WITH_SHELF {
                page.shelf = !page.shelf;
            }
            return;
        }
        if self.layout.width < metric::SIDEBAR_FROM {
            return;
        }
        self.app.preferences.shelf = !self.app.preferences.shelf;
        self.app.preferences.save();
    }

    /// A tooltip's words followed by the keys that do the same thing.
    pub(in crate::ui) fn keys(&self, what: &str, cmd: Cmd) -> String {
        let keys = self.app.preferences.shortcuts.keys(cmd);
        format!("{what}    {}", shortcuts::display(keys))
    }
}

fn percent(share: f32) -> String {
    format!("{}%", (share * 100.) as u32)
}
