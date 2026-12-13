//! The two folders in front set against each other, in the folders themselves. One list
//! owns both columns, so they cannot scroll apart. Only what is ticked is ever sent.
use super::*;
use crate::model::{Comparison, Line};
use engine::compare::{Change, Difference};
use explorer::{Entry, Kind};
use kit::{format, object};
use std::ops::Range;

/// What a difference means for the file on one side, in the fewest words.
fn note(row: &Change, side: Side) -> String {
    match row.difference {
        Difference::Unsupported => if row.entry(side).is_some_and(|e| e.kind == Kind::Link) {
            "a link, left alone"
        } else {
            "can’t be copied"
        }
        .into(),
        Difference::Left | Difference::Right => "only here".into(),
        Difference::Modified => {
            let replaced = row.source == Some(side.opposite());
            match (row.newer(), replaced) {
                (Some(s), true) if s == side => "newer, would be replaced",
                (Some(_), true) => "older, would be replaced",
                (None, true) => "would be replaced",
                (Some(s), false) if s == side => "newer",
                (Some(_), false) => "older",
                (None, false) => "different",
            }
            .into()
        }
    }
}

impl Desktop {
    /// What the headings say beside Name while comparing: how much of it is the same.
    pub(super) fn comparison_summary(&self, side: Side) -> Option<String> {
        let Comparison::Ready(plan, _) = &self.app.comparison else {
            return None;
        };
        if (side != Side::Left && !self.layout.compact) || plan.roots.is_empty() {
            return Some(String::new());
        }
        Some(format!(
            "{} of {} the same",
            plan.matching_roots,
            plan.roots.len()
        ))
    }

    /// The word for sending from one side: it depends on what is on each.
    fn sending(&self, from: Side) -> &'static str {
        let here = |side: Side| self.app.folders.front(side).is_here();
        match (here(from), here(from.opposite())) {
            (true, false) => "upload",
            (false, true) => "download",
            _ => "copy across",
        }
    }

    pub(super) fn compare(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let mut list = col().flex_1().min_h_0();
        let Comparison::Ready(plan, table) = &self.app.comparison else {
            let (say, qualify, stop) = match &self.app.comparison {
                Comparison::Error(e) => (
                    "The folders could not be compared.".to_owned(),
                    e.clone(),
                    "Done",
                ),
                _ => (
                    "Comparing the two folders.".to_owned(),
                    "Names first, then what is inside the ones that differ.".to_owned(),
                    "Stop",
                ),
            };
            return list.child(
                col()
                    .gap(px(10.))
                    .pt(px(26.))
                    .px(px(16.))
                    .child(self.sentence(say, qualify).max_w(px(420.)))
                    .child(
                        row().child(button(stop, p).bg(p.pill).font_weight(STRONG).action(
                            "stop-compare",
                            cx,
                            Action::CloseCompare,
                        )),
                    ),
            );
        };
        let mut header = row()
            .h(px(34.))
            .flex_none()
            .border_b_1()
            .border_color(p.line);
        for s in [Side::Left, Side::Right]
            .into_iter()
            .filter(|&s| self.visible(s))
        {
            let total = table.totals(s);
            let n = total.count;
            let all = n == total.offered.len();
            let width = self.layout.pane(s);
            let narrow = width < 410.;
            let verb = self.sending(s);
            let text = if plan.rows.is_empty() {
                "The two folders are the same".into()
            } else if narrow {
                format!("{n} ticked")
            } else {
                format!("{n} to {verb}")
            };
            let mut section = row()
                .w(px(width))
                .flex_none()
                .pl(px(10.))
                .pr(px(10.))
                .gap(px(if narrow { 6. } else { 10. }));
            if !total.offered.is_empty() {
                section = section.child(tick(n > 0, n > 0 && !all, p).tap(
                    ("all", s as usize),
                    cx,
                    move |d: &mut Self| {
                        let rows = d
                            .app
                            .comparison
                            .table()
                            .map(|table| table.totals(s).offered.iter().collect())
                            .unwrap_or_default();
                        d.apply(Action::TickRows {
                            rows,
                            source: s,
                            on: !all,
                        })
                    },
                ));
            }
            section = section
                .child(label(text).font_weight(STRONG))
                .when(n > 0 && !narrow, |r| {
                    r.child(detail(format::bytes(total.bytes()), p.ink_3))
                })
                .child(div().flex_1());
            if n > 0 {
                let mut word = verb.split(' ').next().unwrap_or(verb).to_owned();
                word[..1].make_ascii_uppercase();
                section = section.child(
                    primary(format!("{word} {n}"), p)
                        .h(px(22.))
                        .px(px(8.))
                        .action(("review", s as usize), cx, Action::Review(s)),
                );
            }
            if self.layout.compact || s == Side::Right {
                section = section.child(button("Done", p).h(px(22.)).action(
                    "compare-done",
                    cx,
                    Action::CloseCompare,
                ));
            }
            header = header.child(section);
        }
        list = list.child(header).child(div().h(px(4.)).flex_none());
        let n = table.lines.len();
        if n > 0 {
            list = list.child(
                uniform_list(
                    "comparison",
                    n,
                    cx.processor(|this, range: Range<usize>, _, cx| {
                        range
                            .map(|i| {
                                let mut line = row().h(px(metric::ROW)).w_full();
                                for s in [Side::Left, Side::Right] {
                                    if this.visible(s) {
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

    /// Tick or clear what a line stands for, or open a folder line to show what is in it.
    pub(super) fn toggle_comparison(&mut self, side: Side, index: usize, expand: bool) {
        let Comparison::Ready(plan, table) = &mut self.app.comparison else {
            return;
        };
        let Some(&line) = table.lines.get(index) else {
            return;
        };
        table.cursor = Some(index);
        self.app.folders.active = side;
        if expand && let Some(group) = line.group(plan) {
            table.expand(plan, group);
        } else {
            let rows = line.choices(plan, side);
            let on = rows.iter().any(|&r| plan.rows[r].source != Some(side));
            self.apply(Action::TickRows {
                rows,
                source: side,
                on,
            });
        }
    }

    /// Size and date, in the widths the headings above them use.
    fn compare_details(&self, body: Div, side: Side, e: &Entry) -> Div {
        let p = self.palette;
        let size = if e.kind == Kind::File {
            format::bytes(e.size)
        } else {
            String::new()
        };
        body.child(detail(size, p.ink_3).w(px(64.)).flex_none().text_right())
            .when(self.layout.pane(side) >= metric::MODIFIED_FROM, |r| {
                r.child(
                    detail(format::date(e.modified), p.ink_3)
                        .w(px(108.))
                        .flex_none(),
                )
            })
    }

    fn compare_cell(&self, i: usize, s: Side, cx: &Context<Self>) -> Div {
        let mut cell = row()
            .h_full()
            .w(px(self.layout.pane(s)))
            .px(px(metric::INSET))
            .flex_none();
        let Comparison::Ready(plan, table) = &self.app.comparison else {
            return cell;
        };
        let Some(&line) = table.lines.get(i) else {
            return cell;
        };
        let p = self.palette;
        let entry = |side| match line {
            Line::Root(i) => plan.roots[i].entry(side),
            Line::Child(i) => plan.rows[i].entry(side),
        };
        let Some(e) = entry(s) else {
            // Where the window shows one side, a file that is only across says so.
            if self.layout.compact
                && let Some(other) = entry(s.opposite())
            {
                cell = cell.child(
                    row()
                        .pl(px(28.))
                        .gap(px(8.))
                        .child(label(other.name.clone()).text_color(p.ink_3))
                        .child(detail("only across the seam", p.ink_3))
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
        let focus = table.cursor == Some(i) && s == self.app.folders.active;
        let description = match (direct, group) {
            (Some(change), _) => note(change, s),
            (_, Some(root)) => {
                format::count(plan.roots[root].changes.len(), "difference", "differences")
            }
            _ => String::new(),
        };
        let key = i * 2 + s as usize;
        let here = self.app.folders.front(s).is_here();
        let icon = if e.kind == Kind::Folder && here {
            Icon::LocalFolder
        } else {
            explorer::view::object_for(&e.name, e.kind)
        };
        let mut body = row()
            .group("comparison-cell")
            .h_full()
            .w_full()
            .rounded(px(6.))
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
                        .tap(("tick", key), cx, move |d: &mut Self| {
                            d.toggle_comparison(s, i, false)
                        }),
                )
            });
        body = body.child(check);
        if let Some(root) = group {
            body = body.child(
                glyph(
                    if table.expanded.contains(&root) {
                        Icon::SortDown
                    } else {
                        Icon::ChevronRight
                    },
                    p.ink_3,
                )
                .size(px(16.)),
            )
        }
        body = body.child(object(icon)).child(
            row()
                .flex_1()
                .gap(px(6.))
                .overflow_hidden()
                .child(label(e.name.clone()).flex_shrink_0().max_w_full())
                .when(!description.is_empty(), |r| {
                    r.child(label(description).text_color(p.ink_3))
                }),
        );
        body = self.compare_details(body, s, e);
        if coverage.total == 0 && group.is_none() {
            cell.child(body)
        } else {
            cell.child(body.tap(("cell", key), cx, move |d: &mut Self| {
                d.toggle_comparison(s, i, true)
            }))
        }
    }

    /// Keys while the two folders are being compared.
    pub(super) fn compare_key(&mut self, key: &str, command: bool) {
        let side = self.app.folders.active;
        let Some(table) = self.app.comparison.table_mut() else {
            if key == "escape" {
                self.apply(Action::CloseCompare);
            }
            return;
        };
        let n = table.lines.len();
        let action = match key {
            "escape" => Action::CloseCompare,
            "enter" => Action::Review(side),
            "left" => Action::Focus(Side::Left),
            "right" => Action::Focus(Side::Right),
            "a" if command => Action::TickRows {
                rows: table.totals(side).offered.iter().collect(),
                source: side,
                on: true,
            },
            "up" | "down" | "home" | "end" if n > 0 => {
                let next = match key {
                    "home" => 0,
                    "end" => n - 1,
                    "up" => table.cursor.unwrap_or(0).saturating_sub(1),
                    _ => table.cursor.map_or(0, |i| (i + 1).min(n - 1)),
                };
                table.cursor = Some(next);
                self.comparison
                    .scroll_to_item(next, ScrollStrategy::Nearest);
                return;
            }
            "space" => {
                if let Some(i) = table.cursor {
                    self.toggle_comparison(side, i, true);
                }
                return;
            }
            _ => return,
        };
        self.apply(action)
    }
}
