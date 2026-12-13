//! The rail is the toolbar and the title bar in one strip. Every tab on it has a measured
//! width and a fixed place, so nothing is squeezed or cut: when there is no room, the path
//! on the front tab loses whole parts from its left.
use super::*;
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
/// Room for the three lights macOS draws at the start of the first rail.
const LIGHTS: f32 = 76.;
/// The three window buttons and the air before them.
const BUTTONS: f32 = 14. + 3. * metric::CONTROL + 4.;
const SCALE: u32 = 3;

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
            icons::image_frame(image::RgbaImage::from_fn(w, h, |i, j| {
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

fn mix(a: Rgba, b: Rgba, amount: f32) -> Rgba {
    let blend = |x: f32, y: f32| x + (y - x) * amount;
    Rgba {
        r: blend(a.r, b.r),
        g: blend(a.g, b.g),
        b: blend(a.b, b.b),
        a: 1.,
    }
}

/// Text that keeps its measured width: it neither wraps nor shortens itself.
fn word(text: impl Into<SharedString>) -> Div {
    div().flex_none().whitespace_nowrap().child(text.into())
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
    fn of(local: bool, p: Palette) -> Self {
        if local {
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

/// Where a tab behind the front one takes you.
#[derive(Clone)]
enum Jump {
    Side(Side),
    Host(String),
}

struct Behind {
    name: SharedString,
    local: bool,
    jump: Jump,
}

impl Desktop {
    /// The width `text` takes on the rail, measured with the font it is drawn in.
    fn measure(&self, text: &str, weight: FontWeight) -> f32 {
        let Some(system) = &self.text else {
            return text.chars().count() as f32 * 7.2;
        };
        let run = TextRun {
            len: text.len(),
            font: Font {
                family: "Inter".into(),
                weight,
                ..Default::default()
            },
            color: Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        system.layout_line(text, px(13.), &[run], None).width.into()
    }

    pub(super) fn rail(&self, side: Side, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let l = self.layout;
        let app = &self.app;
        let local = side == Side::Local;
        let connected = self.connected();
        let listing = local || connected;
        let width = l.pane(side);
        // The rail that starts at the window's edge, and the one that ends at it.
        let first = l.compact || local;
        let last = l.compact || !local;
        let tone = Tone::of(local, p);
        let pane = app.pane(side);

        let mut bar = row()
            .relative()
            .w(px(width))
            .h(px(RAIL))
            .flex_none()
            .items_end();
        let mut taken = 0.;
        if first && l.sidebar == 0. {
            if cfg!(target_os = "macos") {
                bar = bar.child(div().w(px(LIGHTS)).flex_none());
                taken += LIGHTS;
            }
            if l.width >= metric::SIDEBAR_FROM && connected {
                let lead = if cfg!(target_os = "macos") { 0. } else { 8. };
                bar = bar.child(
                    control(Icon::Sidebar, p)
                        .ml(px(lead))
                        .mr(px(6.))
                        .mb(px(LIFT))
                        .tap("show-side", cx, |d| d.app.view.sidebar = Some(true))
                        .tooltip(hint("Show places and hosts", p)),
                );
                taken += lead + metric::CONTROL + 6.;
            }
        } else if !first {
            bar = bar.pl(px(SEAM));
            taken += SEAM;
        }

        // What follows the tabs, measured before them so the path knows its room.
        let plus = !local && connected;
        let queue = last && l.sidebar == 0.;
        let jobs = app.jobs.badge();
        let count = (jobs > 0).then(|| {
            if jobs > 99 {
                "99+".to_owned()
            } else {
                jobs.to_string()
            }
        });
        let settings = last && l.sidebar == 0. && (l.width < metric::SIDEBAR_FROM || !connected);
        let mut tail = if last { 8. } else { SEAM };
        tail += if plus { 4. + metric::CONTROL } else { 0. };
        tail += if listing { metric::CONTROL } else { 0. };
        if queue {
            tail += 2.
                + metric::CONTROL
                + count
                    .as_ref()
                    .map_or(0., |c| self.measure(c, FontWeight(420.)) + 4.);
        }
        tail += if settings { metric::CONTROL } else { 0. };
        tail += if last && self.own_frame { BUTTONS } else { 0. };
        tail += if l.compact && connected {
            6. + metric::CONTROL
        } else {
            0.
        };

        // The tabs behind the front one. In a narrow window the other folder is one of them.
        let mut before = Vec::new();
        let mut after = Vec::new();
        if l.compact && !local {
            before.push(Behind {
                name: leaf(&app.local.path).into(),
                local: true,
                jump: Jump::Side(Side::Local),
            });
        }
        if l.compact && local {
            let name = if connected {
                paths::host_label(&app.book, &app.target)
            } else {
                "Elsewhere".into()
            };
            after.push(Behind {
                name: name.into(),
                local: false,
                jump: Jump::Side(Side::Remote),
            });
        }
        if connected && (!local || l.compact) {
            for host in app.pool.keys().filter(|h| **h != app.target) {
                after.push(Behind {
                    name: paths::host_label(&app.book, host).into(),
                    local: false,
                    jump: Jump::Host(host.clone()),
                });
            }
        }
        let strong = STRONG;
        let plain = FontWeight(420.);
        let behind_width = |b: &Behind| 12. + self.measure(&b.name, plain) + 12.;

        // The front tab: glyph, then the host if it is elsewhere, then the path.
        let live = !local && connected && app.book.production_site(&app.target).is_some();
        let icon = if local {
            Icon::Laptop
        } else if live {
            Icon::Warning
        } else {
            Icon::Host
        };
        let host: Option<SharedString> = if local {
            None
        } else if connected {
            Some(paths::host_label(&app.book, &app.target).into())
        } else {
            Some(
                app.opening
                    .clone()
                    .unwrap_or_else(|| "Elsewhere".into())
                    .into(),
            )
        };
        let filtering = listing && app.view.search == Some(side) && !self.comparing();
        let head = 10. + 20. + host.as_ref().map_or(0., |h| GAP + self.measure(h, strong));
        let others: f32 = before
            .iter()
            .chain(&after)
            .map(|b| behind_width(b) + 2.)
            .sum::<f32>()
            + if after.is_empty() { 0. } else { 4. - TUCK - 2. };
        let room = width - taken - tail - others - head - 6. - SHOULDER - 8. - 2.;

        let steps = if listing {
            model::crumbs::trail(&pane.path, &pane.home)
        } else {
            Vec::new()
        };
        let total = steps.len();
        let slash = self.measure("/", plain) + 12.;
        let name_of = |i: usize| {
            if i == 0 && steps[i].location == pane.home {
                "~"
            } else {
                steps[i].name.as_str()
            }
        };
        let step_width = |i: usize| {
            let last_weight = if host.is_some() { plain } else { strong };
            self.measure(name_of(i), if i + 1 == total { last_weight } else { plain })
        };
        // The most trailing parts that fit, with an ellipsis standing for what was left out.
        let mut shown = total;
        let mut path_width = 0.;
        let dots = self.measure("…", plain) + slash;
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
        let front_width = if filtering {
            (head + GAP + room).clamp(180., 340.)
        } else {
            head + if total > 0 { GAP + path_width } else { 0. } + 6.
        };

        // Lay the group out by hand: tabs behind first, then the front tab, then its shoulder.
        let mut group = div().relative().flex_none().h(px(RAIL));
        let mut x = 0.;
        let behind = |b: Behind, x: f32, tucked: bool, index: usize| {
            let t = Tone::of(b.local, p);
            let jump = b.jump.clone();
            row()
                .absolute()
                .left(px(x))
                .bottom(px(RIM))
                .w(px(behind_width(&b) + if tucked { 4. } else { 0. }))
                .h(px(BACK))
                .pl(px(if tucked { 16. } else { 12. }))
                .pb(px(7.))
                .rounded_t(px(8.))
                .bg(t.behind)
                .text_color(t.behind_ink)
                .hover(move |s| s.text_color(p.ink))
                .child(word(b.name))
                .tap(
                    ("behind", side as usize * 64 + index),
                    cx,
                    move |d| match &jump {
                        Jump::Side(to) => {
                            if d.connected() {
                                d.app.apply(Action::Focus(*to))
                            } else {
                                d.app.view.connect.local = *to == Side::Local
                            }
                        }
                        Jump::Host(host) => d.app.apply(Action::Connect(host.clone())),
                    },
                )
        };
        let mut index = 0;
        for b in before {
            let w = behind_width(&b);
            group = group.child(behind(b, x, false, index));
            x += w + 2.;
            index += 1;
        }
        let front_x = x;
        x += front_width + SHOULDER;
        let mut tucked = true;
        for b in after {
            let w = behind_width(&b) + if tucked { 4. } else { 0. };
            let at = if tucked { x - TUCK } else { x + 2. };
            group = group.child(behind(b, at, tucked, index));
            x = at + w;
            tucked = false;
            index += 1;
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
        if filtering {
            tab = tab.child(glyph(Icon::Search, tone.ink)).child(
                row()
                    .flex_1()
                    .h(px(26.))
                    .rounded(px(6.))
                    .bg(p.surface)
                    .text_color(p.ink)
                    .pl(px(4.))
                    .gap(px(6.))
                    .child(
                        word(leaf(&pane.path))
                            .text_size(px(12.))
                            .text_color(p.ink_2)
                            .px(px(6.))
                            .py(px(1.))
                            .rounded(px(5.))
                            .bg(p.pill),
                    )
                    .child(self.editor(Field::Filter(side), &app.view.search_text))
                    .child(control(Icon::Close, p).size(px(24.)).tap(
                        ("clear", side as usize),
                        cx,
                        move |d| d.clear_filter(side),
                    )),
            );
        } else {
            let mut handle = row().flex_none().gap(px(GAP)).child(glyph(icon, tone.ink));
            if let Some(host) = &host {
                handle = handle.child(word(host.clone()).font_weight(STRONG));
            }
            tab = if listing {
                tab.child(
                    self.menu_button(
                        handle,
                        if local {
                            "endpoint-here"
                        } else {
                            "endpoint-there"
                        },
                        if local { Menu::Places } else { Menu::Host },
                        cx,
                    )
                    .tooltip(hint(
                        if local {
                            "Places on this computer".to_owned()
                        } else {
                            app.target.clone()
                        },
                        p,
                    )),
                )
            } else {
                tab.child(handle)
            };
            if total > 0 {
                let quiet = mix(tone.ink, tone.fill, 0.2);
                let faint = mix(tone.ink, tone.fill, 0.54);
                let mut path = row().flex_none();
                if elided {
                    let above = steps[total - shown - 1].location.clone();
                    path = path
                        .child(word("…").text_color(quiet).tap(
                            ("above", side as usize),
                            cx,
                            move |d| d.app.apply(Action::Navigate(side, above.clone())),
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
                            .tap(("crumb", side as usize * 64 + i), cx, move |d| {
                                if end {
                                    d.ask(Dialog::GoTo(side), to.label());
                                } else {
                                    d.app.apply(Action::Navigate(side, to.clone()))
                                }
                            })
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

        if plus {
            bar = bar.child(
                control(Icon::Plus, p)
                    .ml(px(-4.))
                    .mb(px(LIFT))
                    .action("another-folder", cx, Action::ChooseHost)
                    .tooltip(hint("Open another folder elsewhere", p)),
            );
        }
        bar = bar.child(self.grip(("grip", side as usize), cx));
        if listing && !filtering {
            bar = bar.child(
                self.menu_button(
                    control(Icon::More, p),
                    if local { "folder-here" } else { "folder-there" },
                    Menu::Folder(side),
                    cx,
                )
                .mb(px(LIFT))
                .tooltip(hint("This folder", p)),
            );
        }
        if l.compact && connected {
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
                    .tap("queue", cx, |d| {
                        d.app.view.transfers = !d.app.view.transfers
                    })
                    .tooltip(hint("Transfers", p)),
            );
        }
        if settings {
            bar = bar.child(
                self.menu_button(control(Icon::Sliders, p), "options", Menu::Settings, cx)
                    .mb(px(LIFT))
                    .tooltip(hint("Settings", p)),
            );
        }
        let frame = last && self.own_frame;
        if frame {
            bar = bar.child(self.window_buttons(cx));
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

    /// The empty part of a rail is the title bar: it drags the window, and a double click
    /// zooms it.
    pub(in crate::ui::views) fn grip(
        &self,
        id: impl Into<ElementId>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let grip = div().flex_1().h_full().id(id);
        #[cfg(target_os = "windows")]
        let grip = grip.window_control_area(WindowControlArea::Drag);
        grip.on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, e: &MouseDownEvent, w, _| {
                if e.click_count < 2 {
                    w.start_window_move()
                } else if cfg!(target_os = "macos") {
                    w.titlebar_double_click()
                } else {
                    w.zoom_window()
                }
            }),
        )
    }

    /// Minimise, maximise and close, drawn in the same line as every other glyph. Where the
    /// system draws its own, these are not shown.
    fn window_buttons(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let face = |id: &'static str, mark: AnyElement| {
            row()
                .justify_center()
                .size(px(metric::CONTROL))
                .flex_none()
                .rounded(px(7.))
                .text_color(p.ink_2)
                .child(mark)
                .id(id)
        };
        let dash = div()
            .w(px(10.))
            .h(px(1.5))
            .rounded(px(1.))
            .bg(p.ink_2)
            .into_any_element();
        let frame = div()
            .size(px(10.))
            .rounded(px(3.))
            .border(px(1.5))
            .border_color(p.ink_2)
            .into_any_element();
        let cross = glyph(Icon::Close, p.ink_2).into_any_element();
        let minimise = face("minimise", dash)
            .hover(move |s| s.bg(p.behind))
            .tooltip(hint("Minimise", p));
        let maximise = face("maximise", frame)
            .hover(move |s| s.bg(p.behind))
            .tooltip(hint(
                if self.maximized {
                    "Restore"
                } else {
                    "Maximise"
                },
                p,
            ));
        let close = face("close", cross)
            .hover(move |s| s.bg(p.there))
            .tooltip(hint("Close", p));
        #[cfg(target_os = "windows")]
        let (minimise, maximise, close) = (
            minimise.window_control_area(WindowControlArea::Min),
            maximise.window_control_area(WindowControlArea::Max),
            close.window_control_area(WindowControlArea::Close),
        );
        #[cfg(not(target_os = "windows"))]
        let (minimise, maximise, close) = (
            minimise.on_click(cx.listener(|_, _, w, _| w.minimize_window())),
            maximise.on_click(cx.listener(|_, _, w, _| w.zoom_window())),
            close.on_click(cx.listener(|d, _, w, cx| {
                // The same question the system's own button would lead to.
                if d.app.busy() || !d.app.edits.is_empty() {
                    d.ask(Dialog::Quit, "");
                    cx.notify()
                } else {
                    w.remove_window()
                }
            })),
        );
        row()
            .flex_none()
            .gap(px(2.))
            .ml(px(14.))
            .mb(px(LIFT))
            .child(minimise)
            .child(maximise)
            .child(close)
    }

    /// Without the system's frame nothing resizes the window, so its edges do.
    pub(in crate::ui) fn frame_edges(&self, cx: &Context<Self>) -> Vec<Stateful<Div>> {
        use ResizeEdge::*;
        const EDGE: f32 = 5.;
        const CORNER: f32 = 8.;
        let zone = |id: &'static str, edge: ResizeEdge, cursor: CursorStyle| {
            div().absolute().id(id).cursor(cursor).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _, w, cx| {
                    cx.stop_propagation();
                    w.start_window_resize(edge)
                }),
            )
        };
        let (ns, ew) = (CursorStyle::ResizeUpDown, CursorStyle::ResizeLeftRight);
        let (down, up) = (
            CursorStyle::ResizeUpLeftDownRight,
            CursorStyle::ResizeUpRightDownLeft,
        );
        vec![
            zone("edge-top", Top, ns)
                .top_0()
                .left(px(CORNER))
                .right(px(CORNER))
                .h(px(EDGE)),
            zone("edge-bottom", Bottom, ns)
                .bottom_0()
                .left(px(CORNER))
                .right(px(CORNER))
                .h(px(EDGE)),
            zone("edge-left", Left, ew)
                .left_0()
                .top(px(CORNER))
                .bottom(px(CORNER))
                .w(px(EDGE)),
            zone("edge-right", Right, ew)
                .right_0()
                .top(px(CORNER))
                .bottom(px(CORNER))
                .w(px(EDGE)),
            zone("corner-top-left", TopLeft, down)
                .top_0()
                .left_0()
                .size(px(CORNER)),
            zone("corner-bottom-right", BottomRight, down)
                .bottom_0()
                .right_0()
                .size(px(CORNER)),
            zone("corner-top-right", TopRight, up)
                .top_0()
                .right_0()
                .size(px(CORNER)),
            zone("corner-bottom-left", BottomLeft, up)
                .bottom_0()
                .left_0()
                .size(px(CORNER)),
        ]
    }

    /// The one arrow. It faces the folder it would send to and lights when it can.
    pub(super) fn arrow(&self, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let from = self.app.active;
        let count = self.app.pane(from).selected.len();
        let ready = self.connected()
            && count > 0
            && !self.comparing()
            && !self.app.pane(from.opposite()).loading;
        let icon = if from == Side::Local {
            Icon::ArrowRight
        } else {
            Icon::ArrowLeft
        };
        let face = row()
            .justify_center()
            .size(px(metric::CONTROL))
            .flex_none()
            .rounded(px(14.));
        if !ready {
            return face
                .bg(p.back)
                .border_1()
                .border_color(p.line_strong)
                .child(glyph(icon, p.ink_3))
                .id("send")
                .tooltip(hint("Select something to send it across", p));
        }
        let place = if from == Side::Local {
            paths::host_label(&self.app.book, &self.app.target)
        } else {
            "this computer".into()
        };
        let verb = if from == Side::Local {
            "Upload"
        } else {
            "Download"
        };
        let keys = if cfg!(target_os = "macos") {
            "⌘ ↵"
        } else {
            "Ctrl ↵"
        };
        face.bg(p.accent_fill)
            .child(glyph(icon, p.on_accent))
            .action("send", cx, Action::Send(from))
            .tooltip(hint(format!("{verb} {count} to {place}    {keys}"), p))
    }
}
