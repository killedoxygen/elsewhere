use super::*;
use metric::{ROW, SECTION, TOOLBAR};
use workspace::leaf;

fn entry(icon: Icon, name: impl Into<SharedString>, selected: bool, p: Palette) -> Div {
    row()
        .h(px(ROW))
        .flex_none()
        .pl(px(6.))
        .pr(px(6.))
        .gap(px(6.))
        .rounded(px(7.))
        .when(selected, |s| s.bg(p.pill).font_weight(STRONG))
        .when(!selected, |s| s.hover(move |r| r.bg(p.hover_side)))
        .child(glyph(icon, p.ink_2).size(px(21.)))
        .child(label(name).flex_1())
}
fn group(title: &'static str, p: Palette) -> Div {
    row()
        .h(px(SECTION))
        .flex_none()
        .px(px(8.))
        .child(caption(title, p).font_weight(STRONG))
}
impl Desktop {
    pub(super) fn badge(&self) -> Option<Div> {
        let p = self.palette;
        let count = self.app.jobs.badge();
        (count > 0).then(|| {
            row()
                .min_w(px(17.))
                .h(px(17.))
                .justify_center()
                .rounded(px(6.))
                .px(px(4.))
                .bg(p.accent_fill)
                .text_color(p.on_accent)
                .text_size(px(11.))
                .font_weight(STRONG)
                .child(if count > 99 {
                    "99+".into()
                } else {
                    count.to_string()
                })
        })
    }
    pub(super) fn transfers_button(&self, cx: &Context<Self>) -> impl IntoElement {
        let mut b = control(Icon::Transfers, self.palette).relative();
        if let Some(badge) = self.badge() {
            b = b.child(badge.absolute().top(px(-3.)).right(px(-4.)))
        }
        b.tap("queue", cx, |d| {
            d.app.view.transfers = !d.app.view.transfers
        })
    }
    pub(super) fn sidebar(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let transfers = self.app.view.transfers;
        let head = row()
            .h(px(TOOLBAR))
            .flex_none()
            .gap(px(6.))
            .px(px(4.))
            .when(!transfers, |s| {
                s.child(mark(p))
                    .child(label("Elsewhere").font_weight(STRONG))
            })
            .when(transfers, |s| {
                s.child(
                    control(Icon::Back, p)
                        .tap("return-files", cx, |d| d.app.view.transfers = false),
                )
                .child(label("Transfers").font_weight(STRONG))
            })
            .child(div().flex_1())
            .child(control(Icon::Sidebar, p).tap("hide", cx, |d| d.app.view.sidebar = Some(false)));
        let mut side = col()
            .w(px(metric::SIDEBAR))
            .flex_none()
            .h_full()
            .bg(p.side)
            .border_r_1()
            .border_color(p.line)
            .px(px(8.))
            .pb(px(9.))
            .child(head);
        if transfers {
            side = side.child(self.queue(cx))
        } else {
            side = side.child(self.locations(cx));
            if let Some(activity) = self.activity(false, cx) {
                side = side.child(activity);
            } else {
                side = side.child(entry(Icon::Transfers, "Transfers", false, p).tap(
                    "all-transfers",
                    cx,
                    |d| d.app.view.transfers = true,
                ));
            }
        }
        side.child(self.menu_button(
            entry(Icon::Sliders, "Settings", false, p),
            "settings",
            Menu::Settings,
            cx,
        ))
    }
    fn locations(&self, cx: &Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let app = &self.app;
        let here = &app.local.path;
        let mut list = col()
            .id("places")
            .overflow_y_scroll()
            .flex_1()
            .child(group("Places", p));
        let current = app.pair();
        let other = !app.view.places.iter().any(|place| &place.location == here);
        for (i, place) in app.view.places.iter().enumerate() {
            if place.root && other {
                list = list.child(entry(Icon::Folder, leaf(here), true, p).action(
                    "current",
                    cx,
                    Action::Focus(Side::Local),
                ));
            }
            let dest = place.location.clone();
            list = list.child(entry(place.icon, place.name, &dest == here, p).tap(
                ("place", i),
                cx,
                move |d| {
                    d.app.active = Side::Local;
                    d.app.apply(Action::Navigate(Side::Local, dest.clone()))
                },
            ));
        }
        list = list.child(group("Hosts", p).mt(px(10.)));
        let mut hosts = vec![&app.target];
        hosts.extend(app.pool.keys().filter(|h| **h != app.target));
        let max = hosts.len() + 4;
        for pair in &app.book.recent {
            if hosts.len() >= max {
                break;
            }
            if !hosts.contains(&&pair.host) {
                hosts.push(&pair.host)
            }
        }
        for (i, host) in hosts.into_iter().enumerate() {
            let active = host == &app.target;
            let mut item = entry(Icon::Host, paths::host_label(&app.book, host), active, p);
            if active {
                item = item.child(control(Icon::Eject, p).size(px(24.)).action(
                    "disconnect",
                    cx,
                    Action::Disconnect,
                ));
            }
            list = list.child(item.action(
                ("host", i),
                cx,
                if active {
                    Action::Navigate(Side::Remote, app.remote.home.clone())
                } else {
                    Action::Connect(host.clone())
                },
            ));
        }
        list = list.child(
            entry(Icon::Plus, "Connect…", false, p)
                .text_color(p.ink_3)
                .child(
                    caption(
                        if cfg!(target_os = "macos") {
                            "Cmd K"
                        } else {
                            "Ctrl K"
                        },
                        p,
                    )
                    .pr(px(4.)),
                )
                .action("all-hosts", cx, Action::ChooseHost),
        );
        if !app.book.pairs.is_empty() {
            list = list.child(
                group("Pairs", p)
                    .mt(px(10.))
                    .justify_between()
                    .when(app.linked.is_some(), |s| {
                        s.child(caption("Linked", p).action("unlink", cx, Action::ToggleLink))
                    }),
            );
            for (i, pair) in app.book.pairs.iter().enumerate() {
                list = list.child(
                    entry(
                        Icon::Bookmark,
                        pair.name.clone(),
                        current.as_ref().is_some_and(|c| c.same(pair)),
                        p,
                    )
                    .action(("saved", i), cx, Action::OpenPair(pair.clone(), true))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                            this.open_menu(Menu::RemovePair(i), e.position);
                            cx.notify()
                        }),
                    ),
                );
            }
        }
        list
    }
}
