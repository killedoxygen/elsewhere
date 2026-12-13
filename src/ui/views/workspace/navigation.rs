use super::*;
use metric::{CAPTIONS, TOOLBAR};

impl Desktop {
    pub(super) fn navigation(&self, side: Side, cx: &Context<Self>) -> Div {
        col()
            .flex_none()
            .w_full()
            .child(self.toolbar(side, cx))
            .child(self.captions(side, cx))
    }

    fn toolbar(&self, side: Side, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let pane = self.app.pane(side);
        let width = self.layout.pane(side);
        let mut bar = row()
            .h(px(TOOLBAR))
            .w_full()
            .flex_none()
            .gap(px(3.))
            .px(px(12.))
            .pt(px(3.));
        if self.app.view.search == Some(side) && !self.comparing() {
            return bar.child(
                field(p)
                    .flex_1()
                    .h(px(33.))
                    .gap(px(6.))
                    .px(px(5.))
                    .child(glyph(Icon::Search, p.ink_3))
                    .child(
                        detail(leaf(&pane.path), p.ink_2)
                            .max_w(px(width * 0.27))
                            .px(px(6.))
                            .py(px(2.))
                            .bg(p.pill)
                            .rounded(px(5.)),
                    )
                    .child(self.editor(Field::Filter(side), &self.app.view.search_text))
                    .child(control(Icon::Close, p).tap("clear", cx, move |d| d.clear_filter(side))),
            );
        }

        let mut budget = width - 122.;
        for (icon, id, enabled, nav, tip) in [
            (Icon::Back, "back", !pane.back.is_empty(), Nav::Back, "Back"),
            (
                Icon::Forward,
                "forward",
                !pane.forward.is_empty(),
                Nav::Forward,
                "Forward",
            ),
            (
                Icon::Up,
                "up",
                pane.path.parent().is_some() && (pane.path == pane.home || width > 400.),
                Nav::Go,
                "Up one folder",
            ),
        ] {
            if enabled {
                budget -= 27.;
                bar = bar.child(
                    control(icon, p)
                        .size(px(24.))
                        .action(id, cx, Action::History(side, nav))
                        .tooltip(hint(tip, p)),
                );
            }
        }
        let steps = model::crumbs::trail(&pane.path, &pane.home);
        let n = steps.len();
        let mut start = n;
        for (i, c) in steps.iter().enumerate().rev() {
            budget -= c.name.chars().count() as f32 * if i + 1 == n { 9.5 } else { 7. } + 24.;
            if budget < 0. && i + 1 != n {
                break;
            }
            start = i;
        }
        let mut trail = row().flex_1().overflow_hidden().gap(px(1.));
        if start > 0 {
            trail = trail.child(
                control(Icon::Up, p)
                    .size(px(23.))
                    .action("parent", cx, Action::History(side, Nav::Go))
                    .tooltip(hint("Up one folder", p)),
            );
        }
        for (i, c) in steps.into_iter().enumerate().skip(start) {
            let last = i + 1 == n;
            if i > start {
                trail = trail.child(glyph(Icon::Crumb, p.ink_4).size(px(15.)));
            }
            let full = c.location.label();
            let name = label(c.name)
                .text_color(p.ink_2)
                .px(px(5.))
                .py(px(4.))
                .rounded(px(6.))
                .hover(move |r| r.bg(p.hover))
                .when(last, |r| {
                    r.font_weight(STRONG)
                        .text_color(p.ink)
                        .text_size(px(18.))
                        .line_height(px(23.))
                });
            trail = trail.child(
                name.tap(("crumb", i), cx, move |d| {
                    if last {
                        d.ask(Dialog::GoTo(side), c.location.label());
                    } else {
                        d.app.apply(Action::Navigate(side, c.location.clone()))
                    }
                })
                .tooltip(hint(full, p)),
            );
        }
        bar = bar.child(trail);
        if !self.comparing() {
            if width >= 396. {
                bar = bar.child(
                    control(Icon::NewFolder, p)
                        .tap("create", cx, move |d| d.ask(Dialog::NewFolder(side), ""))
                        .tooltip(hint("New folder", p)),
                );
            }
            bar = bar.child(
                control(Icon::Search, p)
                    .tap("search", cx, move |d| d.filter(side))
                    .tooltip(hint("Filter files", p)),
            );
        }
        bar.child(
            self.menu_button(control(Icon::More, p), "folder", Menu::Folder(side), cx)
                .tooltip(hint("Folder options", p)),
        )
    }

    fn captions(&self, s: Side, cx: &Context<Self>) -> Div {
        let pane = self.app.pane(s);
        let p = self.palette;
        let comparing = self.comparing();
        let sort = |column: Column, name: &'static str| {
            let selected = pane.column == column;
            row()
                .id(name)
                .flex_none()
                .child(caption(name, p))
                .when(!comparing && selected, |r| {
                    r.child(
                        glyph(
                            if pane.descending {
                                Icon::SortDown
                            } else {
                                Icon::SortUp
                            },
                            p.ink_3,
                        )
                        .size(px(18.)),
                    )
                })
                .when(!comparing, |r| {
                    r.cursor_pointer()
                        .hover(move |r| r.text_color(p.ink))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.app.apply(Action::Sort(s, column));
                            cx.notify()
                        }))
                })
        };
        let mut info = row().flex_1().gap(px(8.)).overflow_hidden();
        if let Comparison::Ready(plan) = &self.app.comparison {
            if (s == Side::Local || self.layout.compact) && !plan.roots.is_empty() {
                let matching = plan.matching_roots;
                let total = plan.roots.len();
                info = info.child(caption(format!("{matching} of {total} identical"), p));
            }
        } else if !pane.selected.is_empty() {
            let bytes = pane.selected_bytes();
            info = info.child(
                caption(format!("{} selected", pane.selected.len()), p)
                    .when(s == self.app.active, |c| {
                        c.text_color(p.ink).font_weight(STRONG)
                    }),
            );
            if bytes > 0 && self.layout.pane(s) > 370. {
                info = info.child(caption(format::bytes(bytes), p))
            }
        } else if !pane.search.is_empty() {
            let total = pane.total();
            info = info.child(caption(format!("{} of {total}", pane.visible.len()), p))
        } else if !comparing {
            info = info.child(caption(
                format::count(pane.visible.len(), "item", "items"),
                p,
            ))
        }
        row()
            .h(px(CAPTIONS))
            .flex_none()
            .border_b_1()
            .border_color(p.line)
            .pl(px(19.))
            .pr(px(17.))
            .gap(px(8.))
            .child(sort(Column::Name, "Name"))
            .child(info)
            .child(
                row()
                    .w(px(64.))
                    .justify_end()
                    .child(sort(Column::Size, "Size")),
            )
            .when(self.layout.pane(s) >= metric::MODIFIED_FROM, |r| {
                r.child(
                    row()
                        .w(px(108.))
                        .justify_end()
                        .child(sort(Column::Modified, "Modified")),
                )
            })
    }
}
