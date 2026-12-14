//! Keep a fixed gap between the rails. Only a selection with a destination
//! puts an action there. The divider and both sets of captions stay clear.
use super::*;

pub(super) const COMPACT: f32 = 78.;
const FULL: f32 = 98.;

fn verb(local: bool, destination_local: bool) -> &'static str {
    match (local, destination_local) {
        (true, false) => "Upload",
        (false, true) => "Download",
        _ => "Copy",
    }
}

impl Desktop {
    pub(super) fn seam_inset(&self) -> f32 {
        if self
            .layout
            .pane(Side::Left)
            .min(self.layout.pane(Side::Right))
            >= 380.
        {
            55.
        } else {
            44.
        }
    }

    pub(super) fn seam(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let width = self.button_width();
        Some(
            self.send_button(cx)?
                .absolute()
                .left(px(self.layout.seam - width / 2.))
                .top(px(rail::CENTRE - metric::CONTROL / 2.)),
        )
    }

    fn button_width(&self) -> f32 {
        if self.layout.compact || self.seam_inset() < FULL / 2. {
            COMPACT
        } else {
            FULL
        }
    }

    /// The seam can be dragged to give one folder more room. It shows only while it moves.
    pub(super) fn divider(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let l = self.layout;
        let p = self.palette;
        row()
            .absolute()
            .left(px(l.seam - 3.))
            .w(px(6.))
            .top(px(RAIL + metric::CAPTIONS))
            .bottom_0()
            .justify_center()
            .cursor(CursorStyle::ResizeLeftRight)
            .child(
                div()
                    .w(px(1.))
                    .h_full()
                    .bg(if self.resizing { p.ink_4 } else { p.line }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|d, e: &MouseDownEvent, _, cx| {
                    if e.click_count > 1 {
                        d.view.split = None;
                        d.resizing = false;
                    } else {
                        d.resizing = true;
                    }
                    cx.stop_propagation();
                    cx.notify()
                }),
            )
    }

    /// Include the folder as well as the machine, particularly when several
    /// tabs point to the same host. Only the first two need a label.
    pub(in crate::ui) fn receivers(&self, from: Side) -> (String, usize) {
        let mut tabs = self
            .app
            .folders
            .targets(from)
            .into_iter()
            .filter(|tab| self.app.stage(tab.id) == Stage::Open);
        let Some(first) = tabs.next() else {
            return (String::new(), 0);
        };
        let name = self.tab_name(first);
        let Some(second) = tabs.next() else {
            return (name, 1);
        };
        let total = 2 + tabs.count();
        let text = if total == 2 {
            format!("{name} and {}", self.tab_name(second))
        } else {
            format!("{name} and {} more", total - 1)
        };
        (text, total)
    }

    /// A verb always names the operation, including in single-pane mode
    /// where pointing left or right would imply an invisible destination.
    pub(in crate::ui) fn send_verb(&self, from: Side) -> Option<&'static str> {
        let app = &self.app;
        if app.pane(from).selected.is_empty()
            || self.comparing()
            || [from, from.opposite()].iter().any(|&s| {
                !app.listing(s) || app.pane(s).loading || self.searching(app.folders.front(s).id)
            })
        {
            return None;
        }
        let source = app.folders.front(from);
        let target = app.folders.front(from.opposite());
        Some(verb(source.is_here(), target.is_here()))
    }

    pub(super) fn send_button(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        if self.view.path.is_some() || self.view.naming.is_some() {
            return None;
        }
        let from = self.shown();
        let verb = self.send_verb(from)?;
        let count = self.app.pane(from).selected.len();
        let (to, destinations) = self.receivers(from);
        let description = format!(
            "{verb} {} to {to}",
            kit::format::count(count, "item", "items")
        );
        let title = if destinations > 1 {
            format!("Send to {destinations}")
        } else {
            verb.to_owned()
        };
        let width = self.button_width();
        let p = self.palette;
        let direction = if from == Side::Left { 1. } else { -1. };
        let icon = if from == Side::Left {
            Icon::ArrowRight
        } else {
            Icon::ArrowLeft
        };
        let travel = self
            .motion
            .flight()
            .map(|t| (direction * 20. * t * t * (3. - 2. * t)).round());
        let mark = || {
            let at = |x| {
                glyph(icon, p.on_accent)
                    .size(px(19.))
                    .absolute()
                    .top_0()
                    .left(px(x))
            };
            let x = travel.unwrap_or(0.);
            div()
                .size(px(19.))
                .relative()
                .flex_none()
                .overflow_hidden()
                .child(at(x))
                .when(travel.is_some(), |a| a.child(at(x - direction * 20.)))
        };
        let face = row()
            .h_full()
            .w_full()
            .justify_center()
            .gap(px(2.))
            .when(width == FULL && from == Side::Right, |r| r.child(mark()))
            .child(label(title).font_weight(STRONG).text_size(px(12.)))
            .when(width == FULL && from == Side::Left, |r| r.child(mark()));
        Some(
            row()
                .w(px(width))
                .h(px(metric::CONTROL))
                .flex_none()
                .rounded(px(8.))
                .bg(p.accent_fill)
                .text_color(p.on_accent)
                .hover(move |s| s.bg(kit::mix(p.accent_fill, p.on_accent, 0.09)))
                .child(Reveal::Hint.show(("send-direction", from as usize), face))
                .action("send", cx, Action::Send(from))
                .role(Role::Button)
                .aria_label(description.clone())
                .tooltip(hint(self.keys(&description, "↵"), p)),
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn operation_follows_the_machines_not_the_side() {
        assert_eq!(super::verb(true, false), "Upload");
        assert_eq!(super::verb(false, true), "Download");
        assert_eq!(super::verb(true, true), "Copy");
        assert_eq!(super::verb(false, false), "Copy");
    }
}
