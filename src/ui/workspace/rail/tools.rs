//! Navigation belongs to the location. View and More stay at the far
//! edge of their pane. Transfer activity can only use spare drag space.
use super::*;
use explorer::folder::{Mode, Nav};

pub(super) const UP_GAP: f32 = 4.;
pub(super) const EXPAND_FROM: f32 = 480.;
pub(super) const SPLIT: f32 = 96.;
const ACTIVITY_GAP: f32 = 8.;

pub(super) struct Tools {
    side: PaneId,
    pub browsing: bool,
    pub expanded: bool,
    split: bool,
    last: bool,
    buttons: bool,
}

impl Tools {
    pub fn new(d: &Desktop, side: PaneId, editing: bool) -> Self {
        let l = &d.layout;
        let last = l.top(side) == 0. && l.left_of(side) + l.pane(side) >= l.width - 0.5;
        let browsing = !editing
            && d.app.listing(side)
            && !d.comparing()
            && !d.searching(d.app.folders.front(side).id);
        Self {
            side,
            browsing,
            // Tight panes still offer history in the path menu and commands in More.
            expanded: browsing && !l.compact && l.pane(side) >= EXPAND_FROM,
            split: browsing && !d.app.folders.multiple() && l.pane(side) >= metric::COMPACT_BELOW,
            last,
            buttons: last && d.chrome.buttons,
        }
    }

    /// Reserve the trailing controls before allocating tab slots.
    pub fn width(&self) -> f32 {
        let controls = if self.expanded {
            4.
        } else if self.browsing {
            2.
        } else {
            1.
        };
        controls * FACE
            + EDGE
            + if self.split { SPLIT } else { 0. }
            + if self.buttons { BUTTONS } else { 0. }
    }

    pub fn finish(&self, d: &Desktop, mut bar: Div, free: f32, cx: &Context<Desktop>) -> Div {
        let p = d.palette;
        let side = self.side;
        if d.layout.top(side) == 0. {
            bar = bar.child(kit::window::grip(("grip", side.0), cx));
        } else {
            bar = bar.child(div().flex_1());
        }

        // Never displace a tab or a click target when a job starts or finishes.
        let jobs = if self.last && d.layout.shelf == 0. {
            d.transfer_badge()
        } else {
            0
        };
        let activity = activity(jobs, free);
        if matches!(activity, Activity::Button) {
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
                    .when(d.menu.is_none(), |button| {
                        button.hint(
                            d.keys("Open another folder side by side", Cmd::SplitRight),
                            p,
                        )
                    }),
            );
        }
        if self.expanded {
            for (icon, cmd) in [(Icon::NewFolder, Cmd::NewFolder), (Icon::Search, Cmd::Find)] {
                bar = bar.child(
                    control(icon, p)
                        .mb(px(LIFT))
                        .tap((cmd.title(), side.0), cx, move |d: &mut Desktop| {
                            d.app.folders.focus(side);
                            d.pane_command(side, cmd);
                        })
                        .button_label(cmd.title())
                        .when(d.menu.is_none(), |button| {
                            button.hint(d.keys(cmd.title(), cmd), p)
                        }),
                );
            }
        }
        if self.browsing {
            let mode = d.app.pane(side).mode();
            bar = bar.child(
                d.menu_button(
                    kit::control_face(layout_glyph(mode, p.ink_2), p),
                    ("view", side.0),
                    Menu::View(side),
                    cx,
                )
                .mb(px(LIFT))
                .button_label(format!("View, {}", mode.label()))
                .when(d.menu.is_none(), |button| {
                    button.hint(format!("Change view ({})", mode.label()), p)
                }),
            );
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
        let name = if marked {
            format!(
                "More, {} pending",
                kit::format::count(jobs, "transfer", "transfers")
            )
        } else {
            "More actions".to_owned()
        };
        bar = bar.child(
            d.menu_button(more, ("more", side.0), Menu::More(side), cx)
                .mb(px(LIFT))
                .button_label(name.clone())
                .when(d.menu.is_none(), |button| button.hint(name, p)),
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

impl Desktop {
    pub(super) fn navigation(&self, side: PaneId, expanded: bool, cx: &Context<Self>) -> Piece {
        let p = self.palette;
        let pane = self.app.pane(side);
        let width = FACE * if expanded { 3. } else { 1. } + UP_GAP;
        let mut group = row().flex_none().w(px(width)).mb(px(LIFT));
        let parent = pane.path.parent();
        let controls = [
            (Icon::Back, Cmd::Back, Nav::Back, pane.back.last()),
            (
                Icon::Forward,
                Cmd::Forward,
                Nav::Forward,
                pane.forward.last(),
            ),
            (Icon::Up, Cmd::Parent, Nav::Go, parent.as_ref()),
        ];
        for (icon, cmd, nav, destination) in controls {
            if !expanded && cmd != Cmd::Parent {
                continue;
            }
            let Some(to) = destination else {
                group = group.child(
                    row()
                        .justify_center()
                        .child(glyph(icon, p.ink_3))
                        .size(px(FACE))
                        .flex_none()
                        .opacity(0.35),
                );
                continue;
            };
            let name = if *to == pane.home {
                "Home".into()
            } else {
                to.leaf()
            };
            let title = if cmd == Cmd::Parent {
                "Up"
            } else {
                cmd.title()
            };
            group = group.child(
                control(icon, p)
                    .action((cmd.title(), side.0), cx, Action::History(side, nav))
                    .button_label(cmd.title())
                    .when(self.menu.is_none(), |button| {
                        button.hint(self.keys(&format!("{title} to {name}"), cmd), p)
                    }),
            );
        }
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
