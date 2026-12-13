mod commands;
pub(in crate::ui) mod context;
pub(super) mod counterpart;
mod folder;
mod navigation;

use super::*;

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

    pub(in crate::ui) fn workspace(&mut self, cx: &Context<Self>) -> Div {
        let l = self.layout;
        let mut layout = row().size_full().relative().items_stretch();
        if l.sidebar > 0. {
            layout = layout.child(self.sidebar(cx));
        }
        let mut desk = col().flex_1().h_full().pt(px(l.gutter)).px(px(l.gutter));
        if l.compact {
            desk = desk.child(self.compact_switch(cx));
        }
        let mut folders = row()
            .w_full()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .gap(px(l.gutter));
        let shown = self.shown_side();
        let comparing = self.comparing();
        let mut headers = row().gap(px(l.gutter)).w_full().flex_none();
        let mut tabs = row().gap(px(l.gutter)).w_full().flex_none();
        for side in [Side::Local, Side::Remote] {
            if l.compact && shown != side {
                continue;
            }
            let width = l.pane(side);
            let folder = col()
                .id(("folder-view", side as usize))
                .w(px(width))
                .flex_none();
            if comparing {
                tabs = tabs.child(folder.child(self.folder_tab(side, cx)));
                headers = headers.child(
                    col()
                        .id(("folder-heading", side as usize))
                        .w(px(width))
                        .flex_none()
                        .child(self.navigation(side, cx)),
                );
                continue;
            }
            let folder = folder.child(self.folder_tab(side, cx));
            let mut face = self.paper();
            if !self.connected() && side == Side::Remote {
                face = face.child(self.connection_page(cx));
            } else {
                face = face
                    .child(self.navigation(side, cx))
                    .child(self.files(side, cx));
                if let Some(strip) = self.selection_strip(side, cx) {
                    face = face.child(strip);
                }
            }
            folders = folders.child(folder.child(face));
        }
        if comparing {
            desk = desk
                .child(tabs)
                .child(self.paper().child(headers).child(self.compare(cx)));
        } else {
            desk = desk.child(folders);
        }
        layout = layout.child(desk.child(self.commands(cx)));
        if !l.compact {
            layout = layout.child(self.divider(cx));
        }
        layout
    }

    fn paper(&self) -> Div {
        let p = self.palette;
        col()
            .flex_1()
            .w_full()
            .relative()
            .overflow_hidden()
            .rounded(px(13.))
            .bg(p.surface)
            .shadow_sm()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(10.))
                    .right(px(10.))
                    .h(px(1.))
                    .bg(rgba(if self.dark { 0xffffff16 } else { 0xffffffbd })),
            )
    }

    fn divider(&self, cx: &Context<Self>) -> impl IntoElement {
        let l = self.layout;
        let p = self.palette;
        row()
            .absolute()
            .left(px(l.seam - l.gutter / 2.))
            .w(px(l.gutter))
            .top(px(l.gutter + folder::LIP))
            .bottom(px(commands::HEIGHT))
            .justify_center()
            .cursor(CursorStyle::ResizeLeftRight)
            .child(
                div()
                    .w(px(if self.resizing { 3. } else { 2. }))
                    .h(px(36.))
                    .rounded(px(1.))
                    .bg(if self.resizing {
                        p.ink_3
                    } else {
                        p.line_strong
                    }),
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

    fn compact_switch(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let current = self.shown_side();
        let other = if self.connected() {
            paths::host_label(&self.app.book, &self.app.target)
        } else {
            "Connect".into()
        };
        row()
            .w_full()
            .flex_none()
            .h(px(36.))
            .pb(px(6.))
            .justify_center()
            .children(
                [(Side::Local, "Local".to_owned()), (Side::Remote, other)].map(|(side, name)| {
                    let active = current == side;
                    button(name, p)
                        .w(px((self.layout.width * 0.42).min(160.)))
                        .when(active, |r| r.bg(p.pill).font_weight(STRONG))
                        .when(!active, |r| r.text_color(p.ink_2))
                        .tap(("switch", side as usize), cx, move |d| {
                            if !d.connected() {
                                d.app.view.connect.local = side == Side::Local;
                            } else {
                                d.app.apply(Action::Focus(side));
                            }
                        })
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
