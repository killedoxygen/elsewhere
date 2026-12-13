pub(in crate::ui) mod context;
pub(super) mod counterpart;
mod navigation;
mod rail;

use super::*;
use metric::CAPTIONS;
use rail::RAIL;

impl Desktop {
    pub(in crate::ui::views) fn shown_side(&self) -> Side {
        if self.connected() {
            self.app.active
        } else if self.app.view.connect.local {
            Side::Local
        } else {
            Side::Remote
        }
    }

    /// Two folders standing side by side and filling the window. Each has its rail, then
    /// its headings and files; when comparing, the two share one list under both rails.
    pub(in crate::ui) fn workspace(&mut self, cx: &Context<Self>) -> Div {
        let l = self.layout;
        let p = self.palette;
        let mut layout = row().size_full().relative().items_stretch();
        if l.sidebar > 0. {
            layout = layout.child(self.sidebar(cx));
        }
        let shown = self.shown_side();
        let comparing = self.comparing();
        let mut rails = row().w_full().h(px(RAIL)).flex_none().bg(p.back);
        let mut headings = row().w_full().flex_none();
        let mut folders = row().w_full().flex_1().min_h_0().items_stretch();
        for side in [Side::Local, Side::Remote] {
            if l.compact && shown != side {
                continue;
            }
            let width = l.pane(side);
            rails = rails.child(self.rail(side, cx));
            if comparing {
                headings = headings.child(
                    div()
                        .w(px(width))
                        .flex_none()
                        .child(self.captions(side, cx)),
                );
                continue;
            }
            let mut folder = col()
                .id(("folder-view", side as usize))
                .w(px(width))
                .flex_none()
                .bg(p.surface);
            if !self.connected() && side == Side::Remote {
                folder = folder.child(self.connection_page(cx));
            } else {
                folder = folder
                    .child(self.captions(side, cx))
                    .child(self.files(side, cx));
            }
            folders = folders.child(folder);
        }
        let mut desk = col().flex_1().h_full().relative().child(rails);
        desk = if comparing {
            desk.child(
                col()
                    .flex_1()
                    .w_full()
                    .bg(p.surface)
                    .child(headings)
                    .child(self.compare(cx)),
            )
        } else {
            desk.child(folders)
        };
        layout = layout.child(desk);
        if !l.compact {
            layout = layout.child(self.divider(cx)).child(self.seam(cx));
        }
        layout
    }

    /// What sits between the two folders: the arrow on the rail, and under it the control
    /// for what concerns both of them.
    fn seam(&self, cx: &Context<Self>) -> Div {
        let l = self.layout;
        let p = self.palette;
        let lit = self.comparing() || self.app.linked.is_some();
        let mut seam = div()
            .absolute()
            .left(px(l.seam - metric::CONTROL / 2.))
            .top_0()
            .w(px(metric::CONTROL))
            .h(px(RAIL + CAPTIONS))
            .child(self.arrow(cx).absolute().top(px(9.)).left_0());
        if self.connected() {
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
                    .top(px(RAIL + (CAPTIONS - 20.) / 2.))
                    .left(px(4.))
                    .tooltip(hint(
                        "Both folders: compare, save as a pair, browse together",
                        p,
                    )),
            );
        }
        seam
    }

    /// The seam can be dragged to give one folder more room. It shows only while it moves.
    fn divider(&self, cx: &Context<Self>) -> impl IntoElement {
        let l = self.layout;
        let p = self.palette;
        row()
            .absolute()
            .left(px(l.seam - 3.))
            .w(px(6.))
            .top(px(RAIL + CAPTIONS))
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
                        d.app.view.split = None;
                        d.resizing = false;
                    } else {
                        d.resizing = true;
                    }
                    cx.stop_propagation();
                    cx.notify()
                }),
            )
    }
}

pub(super) fn leaf(location: &Location) -> String {
    let path = location.label();
    path.rsplit(['/', '\\'])
        .find(|s| !s.is_empty())
        .unwrap_or(&path)
        .to_owned()
}
