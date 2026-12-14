//! What sits between the two folders: the arrow that sends, and under it the control for
//! what concerns both of them.
use super::*;

impl Desktop {
    pub(super) fn seam(&self, cx: &Context<Self>) -> Div {
        let l = self.layout;
        let p = self.palette;
        let lit = self.comparing() || self.app.linked.is_some();
        let mut seam = div()
            .absolute()
            .left(px(l.seam - metric::CONTROL / 2.))
            .top_0()
            .w(px(metric::CONTROL))
            .h(px(RAIL + metric::CAPTIONS))
            .child(self.arrow(cx).absolute().top(px(9.)).left_0());
        if self.app.listing(Side::Left) && self.app.listing(Side::Right) {
            let pair = row()
                .justify_center()
                .size(px(20.))
                .rounded(px(6.))
                .bg(p.surface)
                .hover(move |s| s.bg(p.pill))
                .child(glyph(Icon::Swap, if lit { p.accent } else { p.ink_3 }).size(px(17.)));
            seam = seam.child(
                self.menu_button(pair, "pair", Menu::Pair, cx)
                    .absolute()
                    .top(px(RAIL + (metric::CAPTIONS - 20.) / 2.))
                    .left(px(4.))
                    .tooltip(hint(
                        "Both folders: compare, save as a pair, swap, browse together",
                        p,
                    )),
            );
        }
        seam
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

    /// The names of the places the selection would go to, as a sentence would list them.
    pub(in crate::ui) fn receivers(&self, from: Side) -> String {
        let names: Vec<String> = self
            .app
            .folders
            .targets(from)
            .into_iter()
            .filter(|tab| self.app.stage(tab.id) == Stage::Open)
            .map(|tab| match tab.host() {
                Some(host) => words::paths::host_label(&self.app.book, host),
                None => tab.folder.path.leaf(),
            })
            .collect();
        match names.as_slice() {
            [] => String::new(),
            [one] => one.clone(),
            [first, second] => format!("{first} and {second}"),
            [first, rest @ ..] => format!("{first} and {} more", rest.len()),
        }
    }

    /// The one arrow. It faces the folder it would send to and lights when it can.
    pub(super) fn arrow(&self, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let from = self.app.folders.active;
        let count = self.app.pane(from).selected.len();
        let ready = self.app.listing(from)
            && self.app.listing(from.opposite())
            && count > 0
            && !self.comparing()
            && !self.app.pane(from.opposite()).loading;
        let icon = if from == Side::Left {
            Icon::ArrowRight
        } else {
            Icon::ArrowLeft
        };
        let direction = if from == Side::Left { 1. } else { -1. };
        // One arrow exits toward the destination. Its replacement enters from
        // the source. The circular button itself stays exactly under the pointer.
        let travel = self.motion.flight().map(|t| {
            let t = t * t * (3. - 2. * t);
            (direction * 30. * t).round()
        });
        let arrow = |ink| {
            let glyph_at = |x: f32| glyph(icon, ink).absolute().top_0().left(px(x));
            let x = travel.unwrap_or(0.);
            div()
                .size(px(24.))
                .relative()
                .child(glyph_at(x))
                .when(travel.is_some(), |s| s.child(glyph_at(x - direction * 30.)))
                .with_animation(("direction", from as usize), entrance(130), move |a, t| {
                    a.left(px((-direction * 3. * (1. - t)).round()))
                        .opacity(0.65 + 0.35 * t)
                })
        };
        let face = row()
            .justify_center()
            .size(px(metric::CONTROL))
            .flex_none()
            .rounded(px(14.))
            .overflow_hidden()
            .relative()
            .bg(p.back)
            .border_1()
            .border_color(if ready { p.accent_fill } else { p.line_strong })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(14.))
                    .bg(p.accent_fill)
                    .with_spring("ready", kit::motion::switch(ready), |fill, t| {
                        fill.opacity(t)
                    }),
            )
            .child(arrow(if ready { p.on_accent } else { p.ink_3 }));
        if !ready {
            let why = if !self.app.listing(from.opposite()) {
                "Open a folder across the seam to send to it"
            } else {
                "Select something to send it across"
            };
            return face.id("send").tooltip(hint(why, p));
        }
        let to_host = self.app.folders.front(from.opposite()).host().is_some();
        let from_host = self.app.folders.front(from).host().is_some();
        let verb = match (from_host, to_host) {
            (false, true) => "Upload",
            (true, false) => "Download",
            _ => "Copy",
        };
        let what = self.keys(&format!("{verb} {count} to {}", self.receivers(from)), "↵");
        face.action("send", cx, Action::Send(from))
            .tooltip(hint(what, p))
    }
}
