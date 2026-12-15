//! Only the proposed pane changes colour. The other folders retain their
//! contrast, and a right-click offers the same choices as the keyboard.
use super::*;
use face::{chip, paper};
use kit::mix;

const OPEN_KEY: &str = if cfg!(target_os = "macos") {
    "Return"
} else {
    "Enter"
};

fn guidance(plan: &Placement, slot: Rect, p: Palette) -> Option<Div> {
    // Keep the plus centred as the hint changes and the split slides in.
    if plan.dragging() || slot.width < 170. || slot.height < 115. {
        return None;
    }
    let message = if plan.history.is_empty() {
        "Use arrow keys to move".into()
    } else {
        format!("Press {OPEN_KEY} to open")
    };
    Some(
        detail(message, p.ink_2)
            .absolute()
            .top(px((slot.height * 0.5).round() + 28.))
            .opacity(((plan.slide.progress - 0.65) / 0.35).clamp(0., 1.)),
    )
}

pub(super) fn bounds(r: Rect) -> Div {
    row()
        .absolute()
        .left(px(r.x))
        .top(px(r.y))
        .w(px(r.width))
        .h(px(r.height))
        .justify_center()
        .overflow_hidden()
}

impl Desktop {
    pub(in crate::ui) fn placement_view(&self, cx: &Context<Self>) -> Option<Div> {
        let plan = self.placement.as_ref()?;
        let slot = plan.slot?;
        let p = self.palette;
        let mut layer =
            div()
                .absolute()
                .inset_0()
                .occlude()
                .child(div().absolute().inset_0().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|d, _, _, cx| {
                        d.placement = None;
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ));
        let target = bounds(slot)
            .bg(paper(p))
            .when(!plan.dragging(), |s| s.occlude())
            .child(
                chip(p, 1.)
                    .opacity(plan.slide.progress)
                    .id("placement-hint")
                    .when(self.menu.is_none() && !plan.dragging(), |s| {
                        s.tooltip(hint(
                            format!("Open pane    {OPEN_KEY}\nRight-click for placement"),
                            p,
                        ))
                    }),
            )
            .when(self.menu.is_none(), |s| s.children(guidance(plan, slot, p)))
            .when(!plan.overview.is_empty(), |s| s.child(overview(plan, p)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|d, _, _, _| {
                    if let Some(plan) = &mut d.placement {
                        plan.open_at = None;
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|d, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    d.open_menu(Menu::Placement, e.position);
                    cx.notify();
                }),
            )
            .id("place-open")
            .cursor_pointer()
            .on_click(cx.listener(|d, _, _, cx| {
                cx.stop_propagation();
                d.place_pane();
                cx.notify();
            }))
            .role(Role::Button)
            .aria_label("Open new pane")
            .aria_description(format!(
                "Use the arrow keys to position the pane. {OPEN_KEY} opens it. Escape cancels."
            ));
        layer = layer.child(target);
        if plan.dragging() {
            return Some(layer.on_drop(cx.listener(Desktop::drop_pane)));
        }
        // Keep platform text input (including IME composition) available
        // without mounting a field, painting a caret or running a blink timer.
        if self.editing == Some(Field::Placement) {
            let input = self.input.clone();
            layer = layer.track_focus(&input.read(cx).focus).child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, w, cx| {
                        let focus = input.read(cx).focus.clone();
                        w.handle_input(&focus, ElementInputHandler::new(bounds, input.clone()), cx);
                    },
                )
                .absolute()
                .left(px(slot.x + slot.width * 0.5))
                .top(px(slot.y + slot.height * 0.5))
                .size(px(1.)),
            );
        }
        Some(layer)
    }

    pub(in crate::ui) fn placement_menu(&self, m: &mut menus::MenuList) {
        use Direction::*;
        let Some(plan) = &self.placement else { return };
        let p = self.palette;
        let line = |name: &'static str, key| kit::line(p).name(name).trail(kit::caps(key, p));
        m.add(line("Open pane", "↵"), Self::place_pane);
        m.add(line("New tab in same pane", "Tab"), Self::place_tab);
        m.gap();
        for (edge, name, key) in [
            (Left, "Split left", "←"),
            (Right, "Split right", "→"),
            (Up, "Split up", "↑"),
            (Down, "Split down", "↓"),
        ] {
            m.add(line(name, key), move |d| {
                if let Some(plan) = &mut d.placement {
                    plan.steer(edge);
                }
            });
        }
        m.gap();
        if !plan.history.is_empty() {
            m.add(line("Undo direction", "⌫"), |d| {
                if let Some(plan) = &mut d.placement {
                    plan.undo();
                }
            });
        }
        m.add(line("Cancel", "Esc"), |d| d.placement = None);
    }
}

/// In a folded window the actual arrangement is out of sight. A small,
/// non-interactive map identifies the destination without another toolbar.
fn overview(plan: &Placement, p: Palette) -> Div {
    div()
        .absolute()
        .bottom(px(20.))
        .w(px(64.))
        .h(px(36.))
        .children(plan.overview.iter().map(|(r, target)| {
            div()
                .absolute()
                .left(px(r.x * 64.))
                .top(px(r.y * 36.))
                .w(px((r.width * 64. - 2.).max(1.)))
                .h(px((r.height * 36. - 2.).max(1.)))
                .rounded(px(2.))
                .bg(if *target {
                    p.ink_2
                } else {
                    mix(p.well, p.ink, 0.2)
                })
        }))
}
