//! Navigation belongs to the location. View and More stay at the far
//! edge of their pane. Transfer activity can only use spare drag space.
use super::*;
use explorer::folder::{Mode, Nav};

const DISCLOSURE: f32 = 24.;
pub(super) const EXPAND_FROM: f32 = 480.;
pub(super) const SPLIT: f32 = 96.;
const ACTIVITY_GAP: f32 = 8.;

pub(super) struct Tools {
    side: PaneId,
    browsing: bool,
    expanded: bool,
    split: bool,
    top: bool,
    last: bool,
    buttons: bool,
}

impl Tools {
    pub fn new(d: &Desktop, side: PaneId, rect: Rect, editing: bool) -> Self {
        let l = &d.layout;
        let top = rect.y == 0.;
        let last = top && rect.x + rect.width >= l.width - 0.5;
        let browsing = !editing
            && d.app.listing(side)
            && !d.comparing()
            && !d.searching(d.app.folders.front(side).id);
        Self {
            side,
            browsing,
            // Tight panes still offer history in the path menu and commands in More.
            expanded: !l.compact && rect.width >= EXPAND_FROM,
            split: !d.app.folders.empty()
                && !d.app.folders.multiple()
                && rect.width >= metric::COMPACT_BELOW,
            top,
            last,
            buttons: last && d.chrome.buttons,
        }
    }

    /// Reserve the trailing controls before allocating tab slots.
    pub fn width(&self) -> f32 {
        let controls = if self.expanded { 4. } else { 2. };
        controls * FACE
            + EDGE
            + if self.split { SPLIT } else { 0. }
            + if self.buttons { BUTTONS } else { 0. }
    }

    pub fn finish(&self, d: &Desktop, mut bar: Div, free: f32, cx: &Context<Desktop>) -> Div {
        let p = d.palette;
        let side = self.side;
        let grip = ("grip", side.0);
        bar = bar.child(if self.top {
            kit::window::grip(grip, cx)
        } else {
            div().flex_1().id(grip)
        });
        let jobs = if self.last && d.layout.shelf == 0. {
            d.transfer_badge()
        } else {
            0
        };
        let activity = activity(jobs, free);
        if activity == Activity::Button {
            bar = bar.child(d.queue_button(jobs, cx));
        }
        if self.split {
            let panes = row().gap(px(2.)).children((0..2).map(|_| {
                div()
                    .w(px(6.))
                    .h(px(12.))
                    .rounded(px(1.5))
                    .border_1()
                    .border_color(p.ink_2)
            }));
            bar = bar.child(
                kit::control_face(panes, p)
                    .w(px(SPLIT))
                    .gap(px(6.))
                    .mb(px(LIFT))
                    .child(word("Split view").text_color(p.ink_2))
                    .tap("split-view", cx, move |d: &mut Desktop| {
                        d.split_pane(side, Axis::Columns)
                    })
                    .button_label("Split view")
                    .rail_hint(d, || {
                        d.keys("Open another folder side by side", Cmd::SplitRight)
                    }),
            );
        }
        if self.expanded {
            for (icon, cmd) in [(Icon::NewFolder, Cmd::NewFolder), (Icon::Search, Cmd::Find)] {
                if !self.browsing {
                    bar = bar.child(disabled(glyph(icon, p.ink_2)).mb(px(LIFT)));
                    continue;
                }
                bar = bar.child(
                    control(icon, p)
                        .mb(px(LIFT))
                        .tap((cmd.title(), side.0), cx, move |d: &mut Desktop| {
                            d.app.folders.focus(side);
                            d.pane_command(side, cmd);
                        })
                        .button_label(cmd.title())
                        .rail_hint(d, || d.keys(cmd.title(), cmd)),
                );
            }
        }
        let mode = d.app.pane(side).mode();
        if self.browsing {
            bar = bar.child(
                d.menu_button(
                    kit::control_face(layout_glyph(mode, p.ink_2), p),
                    ("view", side.0),
                    Menu::View(side),
                    cx,
                )
                .mb(px(LIFT))
                .button_label(format!("View, {}", mode.label()))
                .rail_hint(d, || format!("Change view ({})", mode.label())),
            );
        } else {
            bar = bar.child(disabled(layout_glyph(mode, p.ink_2)).mb(px(LIFT)));
        }

        let marked = matches!(activity, Activity::Dot);
        let more = control(Icon::More, p).when(marked, |button| {
            button.child(
                div()
                    .absolute()
                    .top(px(3.))
                    .right(px(2.))
                    .size(px(5.))
                    .rounded_full()
                    .bg(p.accent),
            )
        });
        let name: SharedString = if marked {
            format!(
                "More, {} pending",
                kit::format::count(jobs, "transfer", "transfers")
            )
            .into()
        } else {
            "More actions".into()
        };
        bar = bar.child(
            d.menu_button(more, ("more", side.0), Menu::More(side), cx)
                .mb(px(LIFT))
                .rail_hint(d, || name.clone())
                .button_label(name),
        );
        if self.buttons {
            bar = bar.child(kit::window::buttons(d.chrome.maximized, p, cx).mb(px(LIFT)));
        }
        bar.pr(px(EDGE))
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Activity {
    Idle,
    Dot,
    Button,
}

// A fixed slot fits the widest count ("99+"), with room left to drag.
const QUEUE: f32 = 56.;
fn activity(jobs: usize, free: f32) -> Activity {
    if jobs == 0 {
        Activity::Idle
    } else if free >= QUEUE + ACTIVITY_GAP + FACE {
        Activity::Button
    } else {
        Activity::Dot
    }
}

// Keep the same geometry without a hover, click handler or button role.
fn disabled(face: impl IntoElement) -> Div {
    row()
        .justify_center()
        .size(px(FACE))
        .flex_none()
        .opacity(0.42)
        .child(face)
}

pub(super) fn navigation_width(expanded: bool) -> f32 {
    FACE + if expanded { DISCLOSURE } else { 0. } + 4.
}

impl Desktop {
    /// Back always retraces history. The adjacent menu reaches the parent
    /// even when the previous location was somewhere else entirely.
    pub(super) fn navigation(&self, tools: &Tools, cx: &Context<Self>) -> Piece {
        let side = tools.side;
        let p = self.palette;
        let pane = self.app.pane(side);
        let width = navigation_width(tools.expanded);
        let mut group = row().flex_none().w(px(width)).mb(px(LIFT));
        if tools.expanded {
            group = if let Some(to) = pane.back.last().filter(|_| tools.browsing) {
                group.child(
                    control(Icon::ArrowLeft, p)
                        .action(("back", side.0), cx, Action::History(side, Nav::Back))
                        .button_label(Cmd::Back.title())
                        .rail_hint(self, || {
                            let name = words::crumbs::name(to, &pane.home);
                            self.keys(&format!("Back to {name}"), Cmd::Back)
                        }),
                )
            } else {
                group.child(disabled(glyph(Icon::ArrowLeft, p.ink_2)))
            };
        }
        let menu = glyph(Icon::ChevronDown, p.ink_2);
        let size = if tools.expanded { DISCLOSURE } else { FACE };
        group = if tools.browsing {
            group.child(
                self.menu_button(
                    kit::control_face(menu, p).w(px(size)),
                    ("navigate", side.0),
                    Menu::Navigate {
                        side,
                        include_back: !tools.expanded,
                    },
                    cx,
                )
                .button_label("Folder navigation")
                .rail_hint(self, || "Folder navigation and path"),
            )
        } else {
            group.child(disabled(menu).w(px(size)))
        };
        Piece::new(width, group)
    }

    pub(super) fn add_tab(&self, side: PaneId, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let add = control(Icon::Plus, p)
            .mb(px(LIFT))
            .action(("another", side.0), cx, Action::NewTab(side))
            .button_label("New tab")
            .context_menu(Menu::Panes(side), cx)
            .when(self.placement.is_some(), |button| button.invisible())
            .when_some(self.handoff.as_ref(), |button, handoff| {
                button.opacity(handoff.controls())
            })
            .when(self.menu.is_none() && self.placement.is_none(), |button| {
                button.hint(
                    self.keys("New tab", Cmd::NewTab)
                        + "\nDrag to a pane edge to split\nRight-click for pane layout",
                    p,
                )
            });
        self.draggable_add(add, side, cx)
    }

    fn queue_button(&self, jobs: usize, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let count = if jobs > 99 {
            "99+".to_owned()
        } else {
            jobs.to_string()
        };
        let label = kit::format::count(jobs, "transfer", "transfers");
        kit::control_face(
            row()
                .gap(px(3.))
                .child(glyph(Icon::Transfers, p.accent))
                .child(word(count).text_color(p.accent)),
            p,
        )
        .w(px(QUEUE))
        .mr(px(ACTIVITY_GAP))
        .mb(px(LIFT))
        .tap("queue", cx, |d: &mut Self| d.view.transfers = true)
        .button_label(format!("Transfers, {label} pending"))
        .when(self.menu.is_none() && !self.view.transfers, |button| {
            button.hint(self.keys("Transfers", Cmd::Transfers), p)
        })
    }
}

/// A 14px drawing in the same 28px hit area in every mode.
fn layout_glyph(mode: Mode, ink: Rgba) -> Div {
    let bar = |w, h| div().w(px(w)).h(px(h)).rounded(px(1.)).bg(ink);
    match mode {
        Mode::List | Mode::Tree => col().gap(px(3.)).items_end().children((0..3).map(|i| {
            let inset = if mode == Mode::Tree {
                i as f32 * 3.
            } else {
                0.
            };
            row()
                .gap(px(2.))
                .child(bar(2., 2.))
                .child(bar(10. - inset, 2.))
        })),
        Mode::Icons => col()
            .gap(px(2.))
            .children((0..2).map(|_| row().gap(px(2.)).child(bar(6., 6.)).child(bar(6., 6.)))),
        Mode::Columns => row().gap(px(2.)).children((0..3).map(|_| bar(3., 13.))),
    }
}

#[cfg(test)]
mod tests {
    use super::{Activity, activity};

    #[test]
    fn activity_only_uses_space_left_after_navigation() {
        for free in [0., 50., 180.] {
            assert_eq!(activity(0, free), Activity::Idle);
        }
        for jobs in [1, 100, usize::MAX] {
            assert_eq!(activity(jobs, 50.), Activity::Dot);
            assert_eq!(activity(jobs, 180.), Activity::Button);
        }
    }
}
