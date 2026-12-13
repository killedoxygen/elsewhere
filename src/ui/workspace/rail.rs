//! The rail is the toolbar and the title bar in one strip. Every tab on it has a measured
//! width and a fixed place, so nothing is squeezed or cut: when room runs out, the path on
//! the front tab loses whole parts from its left, and then the tabs furthest from the front
//! go into a menu.
use super::*;
use crate::model::{Place, Tab};
use kit::{
    PLAIN, measure, mix,
    window::{BUTTONS, LIGHTS},
};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};

pub(in crate::ui) const RAIL: f32 = metric::TOOLBAR;
const FRONT: f32 = 37.;
const BACK: f32 = 31.;
const SHOULDER: f32 = 27.;
/// How far the tab after the front one sits under its shoulder.
const TUCK: f32 = 17.;
/// The back sheet of the folder in front, showing under its tabs.
const RIM: f32 = 2.;
const GAP: f32 = 7.;
/// Nothing on a rail comes closer to the seam than this; the arrow lives there.
const SEAM: f32 = 24.;
/// A button on the rail is this far from its foot, so its centre is on the label line.
const LIFT: f32 = 7.;
const SCALE: u32 = 3;
/// A glyph takes this much of a tab, whatever is drawn in it.
const GLYPH: f32 = 24.;
/// A field in a tab is at least this wide, and no wider than the second.
const FIELD: (f32, f32) = (200., 360.);
/// What a tab behind says when something in it is waiting for an answer.
const ASKING: &str = "Asking";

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
    /// It belongs to the other side: the window is showing one side at a time.
    across: bool,
    width: f32,
}

impl Desktop {
    /// The width `text` takes on the rail, in the font it is drawn in.
    fn wide(&self, text: &str, weight: FontWeight) -> f32 {
        match &self.text {
            Some(system) => measure(system, text, 13., weight),
            None => text.chars().count() as f32 * 7.2,
        }
    }

    /// What a tab is called when it stands behind: the folder if it is here, the host if
    /// it is elsewhere, and both when another tab on the rail shares the host.
    fn tab_name(&self, tab: &Tab, side: Side) -> String {
        match &tab.place {
            Place::Here => tab.folder.path.leaf(),
            Place::Asking => self
                .app
                .opening(tab.id)
                .map_or_else(|| "Elsewhere".into(), str::to_owned),
            Place::Host(host) => {
                let name = words::paths::host_label(&self.app.book, host);
                let shared = self
                    .app
                    .folders
                    .stack(side)
                    .filter(|other| other.host() == Some(host))
                    .count()
                    > 1;
                if shared {
                    format!("{name}  {}", tab.folder.path.leaf())
                } else {
                    name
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
        let asking = tab.node().is_some_and(|node| {
            self.app
                .jobs
                .group(crate::model::Group::Review)
                .iter()
                .any(|index| self.app.jobs[index].task.to.parent() == node)
        });
        let name = self.tab_name(tab, side);
        let mut width = 12. + self.wide(&name, PLAIN) + 12.;
        if tick.is_some() {
            width += 16. + GAP;
        }
        if asking {
            width += GAP + self.wide(ASKING, PLAIN);
        } else if let Some(share) = arriving {
            width += GAP + self.wide(&percent(share), PLAIN);
        }
        Behind {
            id: tab.id,
            name: name.into(),
            here: tab.is_here(),
            tick,
            arriving,
            asking,
            across,
            width,
        }
    }

    pub(super) fn rail(&self, side: Side, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let l = self.layout;
        let app = &self.app;
        let front = app.folders.front(side);
        let id = front.id;
        let stage = app.stage(id);
        let here = front.is_here();
        let listing = matches!(stage, Stage::Open | Stage::Lost);
        let width = l.pane(side);
        // The rail that starts at the window's edge, and the one that ends at it.
        let first = l.compact || side == Side::Left;
        let last = l.compact || side == Side::Right;
        let tone = Tone::of(here, p);
        let pane = &front.folder;

        let mut bar = row()
            .relative()
            .w(px(width))
            .h(px(RAIL))
            .flex_none()
            .items_end();
        let mut taken = 0.;
        if first && l.shelf == 0. {
            if cfg!(target_os = "macos") {
                bar = bar.child(div().w(px(LIGHTS)).flex_none());
                taken += LIGHTS;
            }
            if l.width >= metric::SIDEBAR_FROM {
                let lead = if cfg!(target_os = "macos") { 0. } else { 8. };
                bar = bar.child(
                    control(Icon::Sidebar, p)
                        .ml(px(lead))
                        .mr(px(6.))
                        .mb(px(LIFT))
                        .tap("show-shelf", cx, |d: &mut Self| d.set_shelf(true))
                        .tooltip(hint("Show the shelf", p)),
                );
                taken += lead + metric::CONTROL + 6.;
            } else if !cfg!(target_os = "macos") {
                bar = bar.child(div().w(px(8.)).flex_none());
                taken += 8.;
            }
        } else if !first {
            bar = bar.pl(px(SEAM));
            taken += SEAM;
        }

        // What follows the tabs, measured before them so the path knows its room.
        let jobs = app.jobs.badge();
        let count = (jobs > 0).then(|| {
            if jobs > 99 {
                "99+".to_owned()
            } else {
                jobs.to_string()
            }
        });
        let queue = last && l.shelf == 0.;
        let editing = listing
            && !self.comparing()
            && (self.view.filter == Some(side) || self.view.path == Some(side));
        let mut tail = if last { 8. } else { SEAM };
        tail += 4. + metric::CONTROL;
        tail += if listing && !editing {
            metric::CONTROL
        } else {
            0.
        };
        if queue {
            tail += 2. + metric::CONTROL + count.as_ref().map_or(0., |c| self.wide(c, PLAIN) + 4.);
        }
        tail += if last && self.chrome.buttons {
            BUTTONS
        } else {
            0.
        };
        tail += if l.compact { 6. + metric::CONTROL } else { 0. };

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

        // The front tab: glyph, then the host if it is elsewhere, then the path.
        let host: Option<SharedString> = match &front.place {
            Place::Here => None,
            Place::Host(host) => Some(words::paths::host_label(&app.book, host).into()),
            Place::Asking => Some(self.tab_name(front, side).into()),
        };
        let live = front
            .host()
            .is_some_and(|host| app.book.production_site(host).is_some());
        let icon = if here {
            Icon::Laptop
        } else if live {
            Icon::Warning
        } else {
            Icon::Host
        };
        let head = 10. + GLYPH + host.as_ref().map_or(0., |h| GAP + self.wide(h, STRONG));
        let fixed = width - taken - tail - head - 6. - SHOULDER - 8. - 2.;
        let spread = |tabs: &[Behind], after: &[Behind]| -> f32 {
            tabs.iter().chain(after).map(|b| b.width + 2.).sum::<f32>()
                + if after.is_empty() { 0. } else { 4. - TUCK - 2. }
        };

        let steps = if listing {
            words::crumbs::trail(&pane.path, &pane.home)
        } else {
            Vec::new()
        };
        let total = steps.len();
        let slash = self.wide("/", PLAIN) + 12.;
        let name_of = |i: usize| {
            if i == 0 && steps[i].location == pane.home {
                "~"
            } else {
                steps[i].name.as_str()
            }
        };
        let last_weight = if host.is_some() { PLAIN } else { STRONG };
        let step_width =
            |i: usize| self.wide(name_of(i), if i + 1 == total { last_weight } else { PLAIN });
        // The last part of the path always shows. Tabs that leave no room for even that
        // go into a menu, the ones furthest from the front first.
        let least = if editing {
            FIELD.0 - head
        } else if total > 0 {
            GAP + step_width(total - 1)
        } else {
            0.
        };
        let mut hidden: Vec<Behind> = Vec::new();
        let more = metric::CONTROL + 2.;
        loop {
            let overflow = if hidden.is_empty() { 0. } else { more };
            if fixed - spread(&before, &after) - overflow >= least
                || (before.is_empty() && after.is_empty())
            {
                break;
            }
            // Drop from whichever end is further from the front.
            if before.len() > after.len() {
                hidden.push(before.remove(0));
            } else if let Some(tab) = after.pop() {
                hidden.push(tab);
            } else {
                hidden.push(before.remove(0));
            }
        }
        let overflow = if hidden.is_empty() { 0. } else { more };
        let room = fixed - spread(&before, &after) - overflow;

        // The most trailing parts that fit, with an ellipsis standing for what was left out.
        let mut shown = total;
        let mut path_width = 0.;
        let dots = self.wide("…", PLAIN) + slash;
        while shown > 0 {
            let parts: f32 =
                (total - shown..total).map(step_width).sum::<f32>() + slash * (shown as f32 - 1.);
            path_width = parts + if shown < total { dots } else { 0. };
            if GAP + path_width <= room || shown == 1 {
                if GAP + path_width > room {
                    path_width = parts;
                }
                break;
            }
            shown -= 1;
        }
        let elided = shown < total
            && path_width
                > (total - shown..total).map(step_width).sum::<f32>() + slash * (shown as f32 - 1.);
        let front_width = if editing {
            (head + room).clamp(FIELD.0, FIELD.1)
        } else {
            head + if total > 0 { GAP + path_width } else { 0. } + 6.
        };

        // Lay the group out by hand: tabs behind first, then the front tab, then its shoulder.
        let mut group = div().relative().flex_none().h(px(RAIL));
        let mut x = 0.;
        for tab in before {
            let w = tab.width;
            group = group.child(self.back_tab(tab, x, false, cx));
            x += w + 2.;
        }
        let front_x = x;
        x += front_width + SHOULDER;
        let mut tucked = true;
        for tab in after {
            let w = tab.width + if tucked { 4. } else { 0. };
            let at = if tucked { x - TUCK } else { x + 2. };
            group = group.child(self.back_tab(tab, at, tucked, cx));
            x = at + w;
            tucked = false;
        }

        let mut tab = row()
            .absolute()
            .left(px(front_x))
            .bottom_0()
            .w(px(front_width))
            .h(px(FRONT))
            .pl(px(10.))
            .pr(px(6.))
            .pb(px(5.))
            .gap(px(GAP))
            .rounded_tl(px(9.))
            .bg(tone.fill)
            .text_color(tone.ink);
        if editing {
            tab = self.tab_field(tab, side, tone, cx);
        } else {
            let mut handle = row().flex_none().gap(px(GAP)).child(glyph(icon, tone.ink));
            if let Some(host) = &host {
                handle = handle.child(word(host.clone()).font_weight(STRONG));
            }
            tab = tab.child(
                self.menu_button(handle, ("tab", id), Menu::Tab(id), cx)
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |d, e: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            d.open_menu(Menu::Past(side), e.position);
                            cx.notify()
                        }),
                    )
                    .tooltip(hint(
                        match front.host() {
                            Some(host) => host.to_owned(),
                            None if here => "This computer".into(),
                            None => "Nowhere yet".into(),
                        },
                        p,
                    )),
            );
            if total > 0 {
                let quiet = mix(tone.ink, tone.fill, 0.2);
                let faint = mix(tone.ink, tone.fill, 0.54);
                let mut path = row().flex_none();
                if elided {
                    let above = steps[total - shown - 1].location.clone();
                    path = path
                        .child(word("…").text_color(quiet).action(
                            ("above", side as usize),
                            cx,
                            Action::Navigate(side, above),
                        ))
                        .child(word("/").mx(px(6.)).text_color(faint));
                }
                for (i, step) in steps.iter().enumerate().skip(total - shown) {
                    let end = i + 1 == total;
                    if i > total - shown {
                        path = path.child(word("/").mx(px(6.)).text_color(faint));
                    }
                    let to = step.location.clone();
                    path = path.child(
                        word(name_of(i).to_owned())
                            .text_color(if end { tone.ink } else { quiet })
                            .when(end && host.is_none(), |w| w.font_weight(STRONG))
                            .hover(move |s| s.text_color(tone.ink))
                            .tap(
                                ("crumb", side as usize * 64 + i),
                                cx,
                                move |d: &mut Self| {
                                    if end {
                                        // The tab is the address bar: its last part turns it into a field.
                                        d.open_path(side);
                                    } else {
                                        d.apply(Action::Navigate(side, to.clone()))
                                    }
                                },
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |d, e: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    d.open_beside(side, i, e.position);
                                    cx.notify()
                                }),
                            )
                            .tooltip(hint(step.location.label(), p)),
                    );
                }
                tab = tab.child(path);
            }
        }
        group = group.child(tab).child(
            img(shoulder(tone.fill))
                .object_fit(ObjectFit::Fill)
                .absolute()
                .left(px(front_x + front_width - 0.5))
                .bottom_0()
                .w(px(SHOULDER))
                .h(px(FRONT)),
        );
        bar = bar.child(group.w(px(x + 8.)));

        if !hidden.is_empty() {
            bar = bar.child(
                self.menu_button(
                    control(Icon::ChevronDown, p),
                    ("more-tabs", side as usize),
                    Menu::Tabs(side),
                    cx,
                )
                .mb(px(LIFT))
                .mr(px(2.))
                .tooltip(hint(
                    kit::format::count(hidden.len(), "more folder", "more folders"),
                    p,
                )),
            );
        }
        bar = bar.child(
            control(Icon::Plus, p)
                .ml(px(-4.))
                .mb(px(LIFT))
                .action(("another", side as usize), cx, Action::NewTab(side))
                .tooltip(hint(self.keys("Another folder behind this one", "T"), p)),
        );
        bar = bar.child(kit::window::grip(("grip", side as usize), cx));
        if listing && !editing {
            bar = bar.child(
                self.menu_button(
                    control(Icon::More, p),
                    ("folder", side as usize),
                    Menu::Folder(side),
                    cx,
                )
                .mb(px(LIFT))
                .tooltip(hint("This folder", p)),
            );
        }
        if l.compact {
            bar = bar.child(self.arrow(cx).ml(px(6.)).mb(px(LIFT)));
        }
        if queue {
            bar = bar.child(
                row()
                    .h(px(metric::CONTROL))
                    .min_w(px(metric::CONTROL))
                    .flex_none()
                    .justify_center()
                    .ml(px(2.))
                    .mb(px(LIFT))
                    .gap(px(4.))
                    .rounded(px(7.))
                    .hover(move |s| s.bg(p.pill))
                    .child(glyph(Icon::Transfers, p.ink_2))
                    .when_some(count, |r, c| r.child(word(c).text_color(p.accent)))
                    .tap("queue", cx, |d: &mut Self| {
                        d.view.transfers = !d.view.transfers
                    })
                    .tooltip(hint(self.keys("Transfers", "J"), p)),
            );
        }
        if last && self.chrome.buttons {
            bar = bar.child(kit::window::buttons(self.chrome.maximized, p, cx).mb(px(LIFT)));
        }
        bar.child(div().w(px(if last { 8. } else { SEAM })).flex_none())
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

    /// A tab that turned into a field: the folder stays as a token and the rest is typed.
    fn tab_field(&self, tab: Div, side: Side, tone: Tone, cx: &Context<Self>) -> Div {
        let pane = self.app.pane(side);
        let filtering = self.view.filter == Some(side);
        let (icon, field, value, hint) = if filtering {
            (
                Icon::Search,
                Field::Filter(side),
                &self.view.filter_text,
                "Filter this folder",
            )
        } else {
            (
                Icon::GoTo,
                Field::Path(side),
                &self.view.path_text,
                "Path or ~/folder",
            )
        };
        // The field is written on the tab itself, in the tab's own ink.
        let quiet = mix(tone.ink, tone.fill, 0.2);
        let mut tab = tab.child(glyph(icon, tone.ink));
        if filtering {
            tab = tab.child(
                word(pane.path.leaf())
                    .text_size(px(12.))
                    .px(px(6.))
                    .py(px(1.))
                    .rounded(px(5.))
                    .bg(mix(tone.fill, tone.ink, 0.14)),
            );
        }
        tab.child(self.editor(field, value, hint).text_color(tone.ink))
            .child(
                row()
                    .justify_center()
                    .size(px(24.))
                    .flex_none()
                    .rounded(px(6.))
                    .hover(move |s| s.bg(mix(tone.fill, tone.ink, 0.14)))
                    .child(glyph(Icon::Close, quiet).size(px(20.)))
                    .tap(("close-field", side as usize), cx, move |d: &mut Self| {
                        if d.view.filter == Some(side) {
                            d.clear_filter(side)
                        }
                        d.view.path = None;
                    }),
            )
    }

    /// One tab standing behind the front one.
    fn back_tab(&self, tab: Behind, x: f32, tucked: bool, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let t = Tone::of(tab.here, p);
        let id = tab.id;
        let mut face = row()
            .absolute()
            .left(px(x))
            .bottom(px(RIM))
            .w(px(tab.width + if tucked { 4. } else { 0. }))
            .h(px(BACK))
            .pl(px(if tucked { 16. } else { 12. }))
            .pr(px(12.))
            .pb(px(7.))
            .gap(px(GAP))
            .rounded_t(px(8.))
            .overflow_hidden()
            .bg(t.behind)
            .text_color(t.behind_ink)
            .hover(move |s| s.text_color(p.ink));
        if let Some(share) = tab.arriving {
            // The tab fills in as its folder does.
            face = face.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(relative(share))
                    .bg(mix(t.behind, p.accent_fill, 0.34)),
            );
        }
        if let Some(on) = tab.tick {
            let ink = mix(p.ink, t.behind, 0.3);
            face = face.child(
                row()
                    .justify_center()
                    .size(px(16.))
                    .flex_none()
                    .rounded(px(5.))
                    .border_1()
                    .border_color(if on { p.ink } else { ink })
                    .when(on, |b| {
                        b.bg(p.ink)
                            .child(glyph(Icon::Check, t.behind).size(px(17.)))
                    })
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
        face = face.child(word(tab.name.clone()));
        if tab.asking {
            face = face.child(word(ASKING).text_color(p.accent));
        } else if let Some(share) = tab.arriving {
            face = face.child(word(percent(share)).text_color(p.accent));
        }
        let across = tab.across;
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
            if across {
                d.app.folders.active = d.app.folders.active.opposite();
            } else {
                d.apply(Action::Bring(id))
            }
        })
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
    pub(in crate::ui) fn set_shelf(&mut self, on: bool) {
        self.app.preferences.shelf = on;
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
