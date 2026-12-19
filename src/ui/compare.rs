//! The two folders in front set against each other, in the folders themselves. One list
//! owns both columns, so they cannot scroll apart. Only what is ticked is ever sent.
use super::*;
use crate::model::{Comparison, Line};
use engine::compare::{Change, Difference};
use explorer::{
    Kind,
    view::{Look, Mark},
};
use kit::format;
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
        let (plan, _) = self.app.comparison.ready()?;
        if (side != Side::Left && !self.layout.compact) || plan.roots.is_empty() {
            return Some(String::new());
        }
        Some(format!(
            "{} of {} the same",
            plan.matching_roots,
            plan.roots.len()
        ))
    }

    pub(super) fn compare(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let mut list = col().flex_1().min_h_0();
        let Some((plan, table)) = self.app.comparison.ready() else {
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
                    .child(row().child(kit::secondary(stop, p).action(
                        "stop-compare",
                        cx,
                        Action::CloseCompare,
                    ))),
            );
        };
        let pair = self.app.folders.pair();
        let local = pair.map(|id| self.app.folders.front(id).is_here());
        let mut header = row()
            .h(px(34.))
            .flex_none()
            .border_b_1()
            .border_color(p.line);
        for (s, id) in [Side::Left, Side::Right].into_iter().zip(pair) {
            if !self.visible(id) {
                continue;
            }
            let total = table.totals(s);
            let n = total.count;
            let all = n == total.offered.len();
            let width = self.layout.rect(id).width;
            let narrow = width < 410.;
            let (verb, word) = match (local[s as usize], local[s.opposite() as usize]) {
                (true, false) => ("upload", "Upload"),
                (false, true) => ("download", "Download"),
                _ => ("copy across", "Copy"),
            };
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
                        let Some((_, table)) = d.app.comparison.ready() else {
                            return;
                        };
                        d.apply(Action::TickRows {
                            rows: table.totals(s).offered.iter().collect(),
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
                        let pair = this.app.folders.pair();
                        let visible = pair.map(|id| this.visible(id));
                        let columns = pair.map(|id| {
                            let key = this.app.folders.front(id).id;
                            (id, this.folder_look(key, id, None))
                        });
                        range
                            .map(|i| {
                                let mut line = row().h(px(metric::ROW)).w_full();
                                for s in [Side::Left, Side::Right] {
                                    if visible[s as usize] {
                                        line = line.child(this.compare_cell(i, s, &columns, cx));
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
        let Some((plan, table)) = self.app.comparison.ready_mut() else {
            return;
        };
        let Some(&line) = table.lines.get(index) else {
            return;
        };
        table.cursor = Some(index);
        self.app.folders.focus(self.app.folders.member(side));
        if expand && let Line::Group(group) = line {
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

    /// One side of one line: the file as its folder would list it, with a tick box before
    /// it and, for a folder with differences inside, the chevron that shows them.
    fn compare_cell(
        &self,
        i: usize,
        s: Side,
        columns: &[(PaneId, Look); 2],
        cx: &Context<Self>,
    ) -> Div {
        let (id, look) = &columns[s as usize];
        let cell = div().h_full().w(px(look.width)).flex_none();
        let Some((plan, table)) = self.app.comparison.ready() else {
            return cell;
        };
        let Some(&line) = table.lines.get(i) else {
            return cell;
        };
        let p = self.palette;
        let entry = |side| match line {
            Line::Same(i) | Line::Group(i) => plan.roots[i].entry(side),
            Line::Direct(i) | Line::Child(i) => plan.rows[i].entry(side),
        };
        let nested = usize::from(matches!(line, Line::Child(_)));
        let Some(e) = entry(s) else {
            // Where the window shows one side, a file that is only across says so.
            let Some(other) = entry(s.opposite()).filter(|_| self.layout.compact) else {
                return cell;
            };
            let mark = Mark {
                note: Some("only in the other pane".into()),
                dim: true,
                ..Default::default()
            };
            let (other_id, other_look) = &columns[s.opposite() as usize];
            let other_look = Look {
                width: look.width,
                ..other_look.clone()
            };
            return cell.child(kit::slot(
                explorer::view::listed(other, &mark, false, &other_look)
                    .check_kept()
                    .indent(nested)
                    .lead_kept()
                    .into_div()
                    .action(("other", i), cx, Action::Focus(*other_id)),
            ));
        };
        let coverage = table.coverage(plan, line, s);
        let selected = coverage.selected > 0;
        let focus = table.cursor == Some(i) && *id == self.shown();
        let (description, receiving) = match line {
            Line::Same(_) => (String::new(), false),
            Line::Group(root) => (
                format::count(plan.roots[root].changes.len(), "difference", "differences"),
                false,
            ),
            Line::Direct(i) | Line::Child(i) => {
                let change = &plan.rows[i];
                (note(change, s), change.source == Some(s.opposite()))
            }
        };
        let key = i * 2 + s as usize;
        let mark = Mark {
            note: Some(description.into()),
            dim: matches!(line, Line::Same(_)),
            ..Default::default()
        };
        let mut shown = explorer::view::listed(e, &mark, false, look)
            .indent(nested)
            .marked(focus);
        shown = if coverage.total > 0 {
            shown.check(
                tick(selected, selected && coverage.selected < coverage.total, p)
                    // What would be replaced offers its tick only when it is looked at.
                    .when(receiving && !focus, |c| {
                        c.opacity(0.)
                            .group_hover("comparison-cell", |h| h.opacity(1.))
                    })
                    .tap(("tick", key), cx, move |d: &mut Self| {
                        d.toggle_comparison(s, i, false)
                    }),
            )
        } else {
            shown.check_kept()
        };
        shown = match line {
            Line::Group(root) => shown.lead(kit::opener(table.expanded.contains(&root), p.ink_3)),
            _ => shown.lead_kept(),
        };
        if coverage.total == 0 && !matches!(line, Line::Group(_)) {
            cell.child(kit::slot(shown.still().into_div()))
        } else {
            cell.child(kit::slot(shown.into_div().group("comparison-cell").tap(
                ("cell", key),
                cx,
                move |d: &mut Self| d.toggle_comparison(s, i, true),
            )))
        }
    }

    /// Keys while the two folders are being compared.
    pub(super) fn compare_key(&mut self, key: &str, command: bool) {
        let side = self.app.folders.side(self.shown());
        let Some((_, table)) = self.app.comparison.ready_mut() else {
            if key == "escape" {
                self.apply(Action::CloseCompare);
            }
            return;
        };
        let n = table.lines.len();
        let action = match key {
            "escape" => Action::CloseCompare,
            "enter" => Action::Review(side),
            "left" => Action::Focus(self.app.folders.member(Side::Left)),
            "right" => Action::Focus(self.app.folders.member(Side::Right)),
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
