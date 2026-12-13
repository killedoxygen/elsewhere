use super::*;
use metric::CAPTIONS;

impl Desktop {
    /// The headings over a folder's files, with the count that fits the moment beside Name.
    pub(super) fn captions(&self, s: Side, cx: &Context<Self>) -> Div {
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
        } else if let Some(note) = self.arriving(s) {
            info = info.child(caption(note, p).text_color(p.ink_2));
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
            .pl(px(16.))
            .pr(px(14.))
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

    /// What the selection in the other folder would mean here: how many would arrive.
    fn arriving(&self, s: Side) -> Option<String> {
        let from = self.app.active;
        if s == from || !self.connected() || self.comparing() {
            return None;
        }
        let count = self.app.pane(from).selected.len();
        (count > 0).then(|| format!("{count} would arrive"))
    }
}
