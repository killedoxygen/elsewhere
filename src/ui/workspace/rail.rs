//! The two rails share one centre line for controls, tab labels and fields.
//! All measurements include the actual margin of each non-shrinking control.
mod front;
mod plan;

use super::*;
use crate::model::{Place, Tab};
use explorer::Location;
use kit::{
    PLAIN, measure, mix,
    window::{BUTTONS, LIGHTS},
};
use plan::{Measured, Slot, plan};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};

pub(in crate::ui) const RAIL: f32 = metric::TOOLBAR;
const FRONT: f32 = 38.;
const BACK: f32 = 34.;
const SHOULDER: f32 = 27.;
/// How far the tab after the front one sits under its shoulder.
const TUCK: f32 = 17.;
/// The back sheet of the folder in front, showing under its tabs.
const RIM: f32 = 2.;
const GAP: f32 = 7.;
// Only the area above the rim belongs to the tab label.
pub(super) const CENTRE: f32 = RAIL - (FRONT + RIM) / 2.;
pub(super) const LIFT: f32 = RAIL - CENTRE - metric::CONTROL / 2.;
const SCALE: u32 = 3;
/// What a tab behind says when something in it is waiting for an answer.
const ASKING: &str = "Sign in";

/// The curve a front tab comes down on. A path cannot be clipped to, so the shape is
/// rendered once per colour at three times the size and scaled by the compositor.
fn shoulder(fill: Rgba) -> Arc<RenderImage> {
    static MADE: LazyLock<Mutex<HashMap<[u8; 3], Arc<RenderImage>>>> =
        LazyLock::new(Default::default);
    let key = [fill.r, fill.g, fill.b].map(|c| (c * 255.) as u8);
    let mut made = MADE.lock().expect("shoulder cache");
    made.entry(key)
        .or_insert_with(|| {
            let (w, h) = (SHOULDER as u32 * SCALE, FRONT as u32 * SCALE);
            kit::image_frame(image::RgbaImage::from_fn(w, h, |i, j| {
                let (x, y) = (
                    (i as f32 + 0.5) / SCALE as f32,
                    (j as f32 + 0.5) / SCALE as f32,
                );
                // The curve runs from the top left to the bottom right with both ends flat.
                let (mut low, mut high) = (0f32, 1f32);
                for _ in 0..18 {
                    let t = (low + high) / 2.;
                    if FRONT * (3. * t * t - 2. * t * t * t) < y {
                        low = t
                    } else {
                        high = t
                    }
                }
                let (t, u) = (low, 1. - low);
                let edge =
                    1.5 * u * u * u + 40.5 * u * u * t + 40.5 * u * t * t + SHOULDER * t * t * t;
                let alpha = ((edge - x) * SCALE as f32 + 0.5).clamp(0., 1.);
                image::Rgba([key[0], key[1], key[2], (alpha * 255.) as u8])
            }))
        })
        .clone()
}

/// The colours of one kind of folder: this computer's, or one that is elsewhere.
#[derive(Clone, Copy)]
struct Tone {
    fill: Rgba,
    ink: Rgba,
    behind: Rgba,
    behind_ink: Rgba,
}

impl Tone {
    fn of(here: bool, p: Palette) -> Self {
        if here {
            Self {
                fill: p.here,
                ink: p.on_here,
                behind: p.behind,
                behind_ink: mix(p.ink, p.behind, 0.16),
            }
        } else {
            Self {
                fill: p.there,
                ink: p.on_there,
                behind: p.behind_there,
                behind_ink: mix(p.ink, p.there, 0.08),
            }
        }
    }
}

/// A tab standing behind the front one, measured and ready to place.
struct Behind {
    id: TabId,
    name: SharedString,
    here: bool,
    /// It can be ticked to receive what is sent across, and whether it is.
    tick: Option<bool>,
    /// How far along what is arriving into it is.
    arriving: Option<f32>,
    /// Something that arrived in it is waiting for an answer.
    asking: bool,
    width: f32,
}

/// Something on the rail beside the tabs, with the width it takes.
struct Piece {
    width: f32,
    element: AnyElement,
    /// It can be put away when there is no room: what it does has another way in.
    spare: bool,
}

impl Piece {
    fn new(width: f32, element: impl IntoElement) -> Self {
        Self {
            width,
            element: element.into_any_element(),
            spare: false,
        }
    }

    fn spare(mut self) -> Self {
        self.spare = true;
        self
    }

    fn space(width: f32) -> Self {
        Self::new(width, div().w(px(width)).flex_none())
    }
}

impl Desktop {
    /// The width `text` takes on the rail, in the font it is drawn in.
    fn wide(&self, text: &str, weight: FontWeight) -> f32 {
        match &self.text {
            Some(system) => measure(system, text, 13., weight).ceil(),
            None => text.chars().count() as f32 * 7.2,
        }
    }

    /// Background tabs and the overflow menu share the same short identity.
    pub(in crate::ui) fn tab_name(&self, tab: &Tab) -> String {
        match &tab.place {
            Place::Here => front::folder_name(tab),
            Place::Asking => self
                .app
                .opening(tab.id)
                .unwrap_or("New connection")
                .to_owned(),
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

    fn behind(&self, tab: &Tab, side: Side, across: bool) -> Behind {
        let active = self.app.folders.active;
        let listing = self.app.stage(tab.id) == Stage::Open;
        // Folders across the seam from where you are can be ticked to receive as well.
        let tick =
            (side != active && listing && !across && !self.layout.compact).then_some(tab.ticked);
        let arriving = tab
            .node()
            .and_then(|node| words::jobs::arriving(&self.app.jobs, &node));
        let asking = self.app.login(tab.id).is_some();
        let name = self.tab_name(tab);
        let mut width = 24. + self.wide(&name, PLAIN).clamp(34., 132.);
        if tick.is_some() {
            width += 16. + GAP;
        }
        if asking {
            width += GAP + self.wide(ASKING, PLAIN);
        } else if arriving.is_some() {
            width += GAP + self.wide("100%", PLAIN);
        }
        Behind {
            id: tab.id,
            name: name.into(),
            here: tab.is_here(),
            tick,
            arriving,
            asking,
            width,
        }
    }

    /// What stands on a rail before its tabs: the lights on macOS, the button that brings
    /// the shelf back, or room for the transfer action.
    fn rail_start(&self, first: bool, cx: &Context<Self>) -> Vec<Piece> {
        let p = self.palette;
        let l = self.layout;
        let mac = cfg!(target_os = "macos");
        let mut pieces = Vec::new();
        if !first {
            pieces.push(Piece::space(self.seam_inset()));
        } else if l.shelf > 0. {
            // Reserve the rest of the toggle's space while the shelf is narrower
            // than the button (and the system window controls on macOS).
            let lead = if mac { LIGHTS } else { 8. };
            let rest = lead + metric::CONTROL + 6. - l.shelf;
            if rest > 0. {
                pieces.push(Piece::space(rest));
            }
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
                        .tooltip(hint("Show the shelf", p)),
                ));
            } else if !mac {
                pieces.push(Piece::space(8.));
            }
        }
        pieces
    }

    /// What stands on a rail after its tabs. Each piece says how wide it is, so the room
    /// left for the tabs is known before they are placed.
    fn rail_end(&self, side: Side, listing: bool, editing: bool, cx: &Context<Self>) -> Vec<Piece> {
        let p = self.palette;
        let l = self.layout;
        let last = l.compact || side == Side::Right;
        let mut pieces = vec![
            Piece::new(
                metric::CONTROL,
                control(Icon::Plus, p)
                    .mb(px(LIFT))
                    .action(("another", side as usize), cx, Action::NewTab(side))
                    .tooltip(hint(self.keys("New tab", "T"), p)),
            )
            .spare(),
            // The window is dragged by whatever room is left over.
            Piece::new(0., kit::window::grip(("grip", side as usize), cx)),
        ];
        if listing && !editing {
            pieces.push(
                Piece::new(
                    metric::CONTROL,
                    self.menu_button(
                        control(Icon::More, p),
                        ("folder", side as usize),
                        Menu::Folder(side),
                        cx,
                    )
                    .mb(px(LIFT))
                    .tooltip(hint("This folder", p)),
                )
                .spare(),
            );
        }
        if l.compact
            && let Some(send) = self.send_button(cx)
        {
            pieces.push(Piece::new(super::seam::COMPACT, send.mb(px(LIFT))));
        }
        if last && l.shelf == 0. {
            let jobs = self.transfer_badge();
            let count = (jobs > 0 && l.pane(side) >= 420.).then(|| {
                if jobs > 99 {
                    "99+".to_owned()
                } else {
                    jobs.to_string()
                }
            });
            let button_width = count
                .as_ref()
                .map_or(metric::CONTROL, |c| 24. + 4. + self.wide(c, PLAIN) + 4.);
            pieces.push(Piece::new(
                2. + button_width,
                row()
                    .h(px(metric::CONTROL))
                    .w(px(button_width))
                    .flex_none()
                    .justify_center()
                    .ml(px(2.))
                    .mb(px(LIFT))
                    .gap(px(4.))
                    .rounded(px(7.))
                    .hover(move |s| s.bg(p.pill))
                    .child(glyph(
                        Icon::Transfers,
                        if jobs > 0 { p.accent } else { p.ink_2 },
                    ))
                    .when_some(count, |r, c| r.child(word(c).text_color(p.accent)))
                    .tap("queue", cx, |d: &mut Self| {
                        d.view.transfers = !d.view.transfers
                    })
                    .tooltip(hint(self.keys("Transfers", "J"), p)),
            ));
        }
        if last && self.chrome.buttons {
            pieces.push(Piece::new(
                BUTTONS,
                kit::window::buttons(self.chrome.maximized, p, cx).mb(px(LIFT)),
            ));
        }
        pieces.push(Piece::space(if last { 8. } else { self.seam_inset() }));
        pieces
    }

    pub(super) fn rail(&self, side: Side, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let l = self.layout;
        let app = &self.app;
        let front = app.folders.front(side);
        let id = front.id;
        let listing = matches!(app.stage(id), Stage::Open | Stage::Lost);
        let editing = listing
            && !self.comparing()
            && (self.view.filter == Some(side) || self.view.path == Some(side));
        let width = l.pane(side);
        let tone = Tone::of(front.is_here(), p);
        let start = self.rail_start(l.compact || side == Side::Left, cx);
        let mut end = self.rail_end(side, listing, editing, cx);
        let beside: f32 = start.iter().chain(&end).map(|piece| piece.width).sum();

        // The tabs behind the front one, in the order they stand. A window showing one
        // side at a time puts the other side's folder among them.
        let stack: Vec<&Tab> = app.folders.stack(side).collect();
        let at = stack.iter().position(|tab| tab.id == id).unwrap_or(0);
        let mut before: Vec<Behind> = stack[..at]
            .iter()
            .map(|tab| self.behind(tab, side, false))
            .collect();
        let mut after: Vec<Behind> = stack[at + 1..]
            .iter()
            .map(|tab| self.behind(tab, side, false))
            .collect();
        if l.compact {
            let other = app.folders.front(side.opposite());
            let across = self.behind(other, side.opposite(), true);
            if side == Side::Right {
                before.insert(0, across)
            } else {
                after.push(across)
            }
        }

        let face = self.front(front, listing);
        let plan = plan(&Measured {
            room: width - beside,
            face: face.width(),
            spare: end
                .iter()
                .filter(|piece| piece.spare)
                .map(|piece| piece.width)
                .collect(),
            before: before.iter().map(|tab| tab.width).collect(),
            after: after.iter().map(|tab| tab.width).collect(),
            editing,
        });
        before.drain(..plan.dropped.0);
        after.truncate(after.len() - plan.dropped.1);
        // The controls with no room are put away, the first of them first.
        let mut put_away = plan.spared;
        end.retain(|piece| {
            let goes = piece.spare && put_away > 0;
            put_away -= usize::from(goes);
            !goes
        });

        let mut group = div()
            .relative()
            .flex_none()
            .h(px(RAIL))
            .w(px(plan.width))
            .overflow_hidden();
        // The curved shoulder must travel with the face all the way to the rim.
        let lift = px(-self.motion.tab_offset(side));
        for (tab, slot) in before.into_iter().zip(&plan.before) {
            group = group.child(self.back_tab(tab, *slot, cx));
        }
        for (tab, slot) in after.into_iter().zip(&plan.after) {
            group = group.child(self.back_tab(tab, *slot, cx));
        }
        let tab = row()
            .absolute()
            .left(px(plan.front_x))
            .bottom(lift)
            .w(px(plan.front_width))
            .h(px(FRONT))
            .pb(px(RIM))
            .rounded_tl(px(9.))
            .bg(tone.fill)
            .text_color(tone.ink);
        let tab = if editing {
            self.tab_field(tab, side, plan.front_width, tone, cx)
        } else {
            self.tab_path(tab, side, face, plan.front_width, tone, cx)
        };
        group = group.child(tab).child(
            img(shoulder(tone.fill))
                .object_fit(ObjectFit::Fill)
                .absolute()
                .left(px(plan.front_x + plan.front_width - 0.5))
                .bottom(lift)
                .w(px(SHOULDER))
                .h(px(FRONT)),
        );

        let mut bar = row()
            .relative()
            .w(px(width))
            .overflow_hidden()
            .h(px(RAIL))
            .flex_none()
            .items_end()
            .children(start.into_iter().map(|piece| piece.element))
            .child(group);
        if plan.hidden() > 0 {
            bar = bar.child(
                self.menu_button(
                    control(Icon::ChevronDown, p),
                    ("more-tabs", side as usize),
                    Menu::Tabs(side),
                    cx,
                )
                .mb(px(LIFT))
                .mr(px(plan::MORE - metric::CONTROL))
                .tooltip(hint(
                    kit::format::count(plan.hidden(), "more folder", "more folders"),
                    p,
                )),
            );
        }
        bar.children(end.into_iter().map(|piece| piece.element))
            // The back sheet of the folder in front, under everything on the rail.
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(RIM))
                    .bg(tone.fill),
            )
    }

    /// One tab standing behind the front one.
    fn back_tab(&self, tab: Behind, slot: Slot, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let t = Tone::of(tab.here, p);
        let id = tab.id;
        let mut face = row()
            .absolute()
            .left(px(slot.x))
            .bottom(px(RIM))
            .w(px(slot.width))
            .h(px(BACK))
            .pl(px(if slot.tucked { 16. } else { 12. }))
            .pr(px(12.))
            .pb(px(2. * (RAIL - RIM - CENTRE) - BACK))
            .gap(px(GAP))
            .rounded_t(px(8.))
            .overflow_hidden()
            .bg(t.behind)
            .text_color(t.behind_ink)
            .hover(move |s| s.text_color(p.ink));
        if let Some(share) = tab.arriving {
            face = face.child(kit::progress_fill(
                id,
                share,
                mix(t.behind, p.accent_fill, 0.34),
                self.app.preferences.reduce_motion,
            ));
        }
        if let Some(on) = tab.tick {
            let tone = Palette {
                surface: t.behind,
                ink_4: mix(p.ink, t.behind, 0.3),
                ..p
            };
            face = face.child(
                tick(on, false, tone)
                    .id(("tick", id))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |d, _, _, cx| {
                        cx.stop_propagation();
                        d.apply(Action::Tick(id));
                        cx.notify()
                    }))
                    .tooltip(hint("Also send to this folder", p)),
            );
        }
        face = face.child(label(tab.name.clone()).flex_1());
        if tab.asking {
            face = face.child(word(ASKING).text_color(p.accent));
        } else if let Some(share) = tab.arriving {
            face = face.child(word(percent(share)).text_color(p.accent));
        }
        let tooltip = self.app.folders.tab(id).and_then(|t| t.node()).map_or_else(
            || tab.name.to_string(),
            |node| words::paths::sentence(&self.app, &node),
        );
        // Rows let go on a tab are sent to its folder without bringing it forward.
        let lit = mix(t.behind, p.accent_fill, 0.34);
        let face = face
            .drag_over::<explorer::view::Dragged>(move |style, _, _, _| style.bg(lit))
            .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(lit))
            .on_drop(
                cx.listener(move |d, dragged: &explorer::view::Dragged, _, cx| {
                    cx.stop_propagation();
                    d.drop_on_tab(id, dragged.from, dragged.generation);
                    cx.notify()
                }),
            )
            .on_drop(cx.listener(move |d, paths: &ExternalPaths, _, cx| {
                cx.stop_propagation();
                if let Some(to) = d.app.folders.tab(id).and_then(|tab| tab.node()) {
                    d.apply(Action::Drop(paths.paths().to_vec(), to));
                }
                cx.notify()
            }));
        face.tap(("behind", id), cx, move |d: &mut Self| {
            d.apply(Action::Bring(id))
        })
        .tooltip(hint(tooltip, p))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |d, e: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                d.open_menu(Menu::Tab(id), e.position);
                cx.notify()
            }),
        )
        .on_mouse_down(
            MouseButton::Middle,
            cx.listener(move |d, _, _, cx| {
                cx.stop_propagation();
                d.apply(Action::CloseTab(id));
                cx.notify()
            }),
        )
    }

    /// Turn a side's tab into a field holding its path, written from home where it can be.
    pub(in crate::ui) fn open_path(&mut self, side: Side) {
        let pane = self.app.pane(side);
        let path = words::paths::shorten(&pane.path.label(), &pane.home.label());
        self.app.folders.active = side;
        self.view.open_path(side, path);
    }

    /// Send what was picked up in one folder to the folder of a tab it was let go on.
    fn drop_on_tab(&mut self, onto: TabId, from: TabId, generation: u64) {
        let current = self
            .app
            .folders
            .tab(from)
            .is_some_and(|tab| tab.folder.generation == generation);
        let source = self.app.folders.side_of(from);
        let to = self
            .app
            .folders
            .tab(onto)
            .filter(|_| self.app.stage(onto) == Stage::Open)
            .and_then(|tab| tab.node());
        if let (Some(source), Some(to), true) = (source, to, current && onto != from) {
            let items = self.app.selection(source);
            self.apply(Action::SendTo(items, to));
        }
    }

    /// Show or put away the shelf, and remember the choice.
    pub(in crate::ui) fn toggle_shelf(&mut self) {
        self.app.preferences.shelf = !self.app.preferences.shelf;
        self.app.preferences.save();
    }

    /// A tooltip's words followed by the keys that do the same thing.
    pub(in crate::ui) fn keys(&self, what: &str, key: &str) -> String {
        let command = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl"
        };
        format!("{what}    {command} {key}")
    }
}

fn percent(share: f32) -> String {
    format!("{}%", (share * 100.) as u32)
}
