use super::*;
use crate::{
    ui::model::sides::Line,
    workspace::compare::{Change, Difference},
};
use std::ops::Range;

// One virtual list owns both columns. Their scroll positions cannot drift apart.
impl Desktop {
    pub(super) fn compare(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let mut list = col().flex_1();
        let Comparison::Ready(plan) = &self.app.comparison else {
            let (message, button_text) = match &self.app.comparison {
                Comparison::Error(e) => (e.clone(), "Done"),
                _ => (String::from("Comparing names and contents…"), "Stop"),
            };
            return list.child(
                row()
                    .h(px(34.))
                    .px(px(12.))
                    .child(label(message).flex_1())
                    .child(button(button_text, p).action("stop-compare", cx, Action::CloseCompare)),
            );
        };
        let shown = |s| !self.layout.compact || s == self.app.active;
        let mut header = row()
            .gap(px(self.layout.gutter))
            .h(px(34.))
            .flex_none()
            .border_b_1()
            .border_color(p.line);
        for s in [Side::Local, Side::Remote]
            .into_iter()
            .filter(|&s| shown(s))
        {
            let total = self.app.view.table.totals(s);
            let n = total.count;
            let all = n == total.offered.len();
            let width = self.layout.pane(s);
            let narrow = width < 410.;
            let text = if plan.rows.is_empty() {
                "Folders match".into()
            } else if narrow {
                format!("{n} selected")
            } else if s == Side::Local {
                format!("{n} to upload")
            } else {
                format!("{n} to download")
            };
            let mut section = row()
                .w(px(width))
                .px(px(10.))
                .gap(px(if narrow { 6. } else { 10. }));
            if !total.offered.is_empty() {
                section = section.child(tick(n > 0, n > 0 && !all, p).tap(
                    ("all", s as usize),
                    cx,
                    move |d| {
                        d.app.apply(Action::Tick {
                            rows: d.app.view.table.totals(s).offered.iter().collect(),
                            source: s,
                            on: !all,
                        })
                    },
                ));
            }
            section = section
                .child(label(text).font_weight(STRONG).text_size(px(12.5)))
                .when(n > 0 && !narrow, |r| {
                    r.child(detail(format::bytes(total.bytes()), p.ink_2))
                })
                .child(div().flex_1());
            if n > 0 {
                let direction = if s == Side::Local {
                    "Upload"
                } else {
                    "Download"
                };
                let review = if narrow {
                    format!("{direction}…")
                } else {
                    format!("{direction} {n}…")
                };
                section = section.child(primary(review, p).h(px(22.)).px(px(8.)).action(
                    ("review", s as usize),
                    cx,
                    Action::Review(s),
                ));
            }
            if self.layout.compact || s == Side::Remote {
                section = section.child(button("Done", p).px(px(4.)).action(
                    "compare-done",
                    cx,
                    Action::CloseCompare,
                ));
            }
            header = header.child(section);
        }
        list = list.child(header).child(div().h(px(4.)).flex_none());
        let n = self.app.view.table.lines.len();
        if n > 0 {
            list = list.child(
                uniform_list(
                    "comparison",
                    n,
                    cx.processor(|this, range: Range<usize>, _, cx| {
                        range
                            .map(|i| {
                                let mut line = row()
                                    .h(px(metric::ROW))
                                    .w_full()
                                    .gap(px(this.layout.gutter));
                                for s in [Side::Local, Side::Remote] {
                                    if !this.layout.compact || s == this.app.active {
                                        line = line.child(this.compare_cell(i, s, cx));
                                    }
                                }
                                line
                            })
                            .collect()
                    }),
                )
                .track_scroll(&self.comparison)
                .flex_1()
                .w_full(),
            );
        }
        list
    }
    pub(super) fn toggle_comparison(&mut self, side: Side, index: usize, expand: bool) {
        let Comparison::Ready(plan) = &self.app.comparison else {
            return;
        };
        let table = &mut self.app.view.table;
        let Some(&line) = table.lines.get(index) else {
            return;
        };
        self.app.active = side;
        table.cursor = Some(index);
        if expand && let Some(group) = line.group(plan) {
            table.expand(plan, group);
        } else {
            let rows = line.choices(plan, side);
            let on = rows.iter().any(|&r| plan.rows[r].source != Some(side));
            self.app.apply(Action::Tick {
                rows,
                source: side,
                on,
            });
        }
    }

    fn compare_cell(&self, i: usize, s: Side, cx: &Context<Self>) -> Div {
        let mut cell = row()
            .h_full()
            .w(px(self.layout.pane(s)))
            .px(px(6.))
            .flex_none();
        let Comparison::Ready(plan) = &self.app.comparison else {
            return cell;
        };
        let table = &self.app.view.table;
        let Some(&line) = table.lines.get(i) else {
            return cell;
        };
        let p = self.palette;
        let entry = |side| match line {
            Line::Root(i) => plan.roots[i].entry(side),
            Line::Child(i) => plan.rows[i].entry(side),
        };
        let Some(e) = entry(s) else {
            if self.layout.compact
                && let Some(other) = entry(s.opposite())
            {
                cell = cell.child(
                    row()
                        .gap(px(8.))
                        .child(glyph(Icon::Swap, p.ink_3))
                        .child(label(other.name.clone()).text_color(p.ink_3))
                        .action(("other", i), cx, Action::Focus(s.opposite())),
                );
            }
            return cell;
        };
        let direct = line.direct(plan).map(|id| &plan.rows[id]);
        let group = line.group(plan);
        let coverage = table.coverage(plan, line, s);
        let selected = coverage.selected > 0;
        let receiving = direct.is_some_and(|r| r.source == Some(s.opposite()));
        let same = direct.is_none() && group.is_none();
        let focus = table.cursor == Some(i) && s == self.app.active;
        let description = match (direct, group) {
            (Some(change), _) => note(change, s),
            (_, Some(root)) => {
                format::count(plan.roots[root].changes.len(), "difference", "differences")
            }
            _ => String::new(),
        };
        let key = i * 2 + s as usize;
        let mut body = row()
            .group("comparison-cell")
            .h_full()
            .w_full()
            .rounded(px(7.))
            .pl(px(if matches!(line, Line::Child(_)) {
                22.
            } else {
                4.
            }))
            .pr(px(8.))
            .gap(px(8.))
            .when(same, |r| r.opacity(0.44))
            .when(!same, |r| r.hover(move |h| h.bg(p.hover)))
            .when(focus, |r| r.bg(p.hover));
        let check = div()
            .flex_none()
            .size(px(16.))
            .when(coverage.total > 0, |r| {
                r.child(
                    tick(selected, selected && coverage.selected < coverage.total, p)
                        .when(receiving && !focus, |c| {
                            c.opacity(0.)
                                .group_hover("comparison-cell", |h| h.opacity(1.))
                        })
                        .tap(("tick", key), cx, move |d| d.toggle_comparison(s, i, false)),
                )
            });
        body = body.child(check);
        if let Some(root) = group {
            body = body.child(
                glyph(
                    if table.expanded.contains(&root) {
                        Icon::ChevronDown
                    } else {
                        Icon::Forward
                    },
                    p.ink_3,
                )
                .size(px(15.)),
            )
        }
        body = body
            .child(object(explorer::view::object_for(&e.name, e.kind)))
            .child(
                row()
                    .flex_1()
                    .gap(px(5.))
                    .child(label(e.name.clone()))
                    .when(!description.is_empty(), |r| {
                        r.child(label(description).text_color(p.ink_3))
                    }),
            );
        body = self.metadata(body, s, e);
        if coverage.total == 0 && group.is_none() {
            cell.child(body)
        } else {
            cell.child(body.tap(("cell", key), cx, move |d| d.toggle_comparison(s, i, true)))
        }
    }
}
fn note(row: &Change, side: Side) -> String {
    match row.difference {
        Difference::Unsupported => if row.entry(side).is_some_and(|e| e.kind == Kind::Link) {
            "link skipped"
        } else {
            "can’t be copied"
        }
        .into(),
        Difference::Local | Difference::Remote => "only here".into(),
        Difference::Modified => {
            let replacing = row.source == Some(side.opposite());
            match (row.newer(), replacing) {
                (Some(s), true) if s == side => "replacing newer copy",
                (Some(_), true) => "replacing older copy",
                (None, true) => "will be replaced",
                (Some(s), false) if s == side => "newer",
                (Some(_), false) => "older",
                (None, false) => "different",
            }
            .into()
        }
    }
}
