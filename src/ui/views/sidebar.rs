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
    pub(super) fn sidebar(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let transfers = self.app.view.transfers;
        // The shelf's top row is part of the title bar: the lights on macOS, the button
        // that puts the shelf away, and room to drag the window by.
        let hide = control(Icon::Sidebar, p)
            .mb(px(7.))
            .tap("hide", cx, |d| d.app.view.sidebar = Some(false))
            .tooltip(hint("Hide the shelf", p));
        let mut head = row()
            .h(px(TOOLBAR))
            .flex_none()
            .items_end()
            .gap(px(6.))
            .when(cfg!(target_os = "macos"), |s| s.pl(px(68.)));
        head = if transfers {
            head.child(
                control(Icon::Back, p)
                    .mb(px(7.))
                    .tap("return-files", cx, |d| d.app.view.transfers = false),
            )
            .child(label("Transfers").font_weight(STRONG).mb(px(12.)))
            .child(kit::window::grip("shelf-grip", cx))
            .child(hide)
        } else {
            head.child(hide).child(kit::window::grip("shelf-grip", cx))
        };
        let mut side = col()
            .w(px(metric::SIDEBAR))
            .flex_none()
            .h_full()
            .bg(p.back)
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
            .child(group("Here", p));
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
        list = list.child(group("Elsewhere", p).mt(px(10.)));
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
