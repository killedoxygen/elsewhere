//! Before a comparison sends anything it says how much, which way, and what it replaces.
use super::*;
use kit::format;

impl Desktop {
    pub(super) fn review(&self, source: Side, both: bool, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let Some((_, table)) = self.app.comparison.ready() else {
            return div();
        };
        let local = self
            .app
            .folders
            .pair()
            .map(|id| self.app.folders.front(id).is_here());
        let verb = |s: Side| match (local[s as usize], local[s.opposite() as usize]) {
            (true, false) => "Upload",
            (false, true) => "Download",
            _ if s == Side::Left => "Copy to the right",
            _ => "Copy to the left",
        };
        let mut body = col().gap(px(10.));
        let from = table.totals(source);
        let back = table.totals(source.opposite());
        let first = from.replacements.len();
        let count = first + if both { back.replacements.len() } else { 0 };
        let total = from.count + if both { back.count } else { 0 };
        body = body.child(self.sentence(
            format!("Send {}?", format::count(total, "item", "items")),
            match count {
                0 => "Nothing is replaced and nothing is deleted.".to_owned(),
                1 => "1 file is replaced. Nothing is deleted.".to_owned(),
                n => format!("{n} files are replaced. Nothing is deleted."),
            },
        ));
        // Sending the other way as well is an option, and carries a tick box. The line
        // above it keeps the box's room so the two read as one list.
        for (s, t) in [(source, from), (source.opposite(), back)] {
            if t.count == 0 {
                continue;
            }
            let line = kit::line(p)
                .raised()
                .name(format!(
                    "{} {}",
                    verb(s),
                    format::count(t.count, "item", "items")
                ))
                .trail(detail(format::bytes(t.bytes()), p.ink_3).flex_none());
            body = if s != source {
                body.child(line.check(tick(both, false, p)).into_row().tap(
                    "include-other",
                    cx,
                    move |d: &mut Self| {
                        d.view.dialog = Some(Dialog::Review {
                            source,
                            both: !both,
                        })
                    },
                ))
            } else if back.count > 0 {
                body.child(line.still().check_kept().into_row())
            } else {
                body.child(line.still().into_row())
            };
        }
        if count > 0 {
            let height = (count as f32 * metric::ROW)
                .min(214.)
                .min(self.layout.height - 262.);
            body = body.child(
                uniform_list(
                    "replacements",
                    count,
                    cx.processor(move |this, range: std::ops::Range<usize>, _, _| {
                        let Some((plan, table)) = this.app.comparison.ready() else {
                            return Vec::new();
                        };
                        let p = this.palette;
                        range
                            .filter_map(|i| {
                                let (s, k) = if i < first {
                                    (source, i)
                                } else {
                                    (source.opposite(), i - first)
                                };
                                let index = table.totals(s).replacements.get(k)?;
                                Some(
                                    kit::line(p)
                                        .still()
                                        .glyph(
                                            if s == Side::Left {
                                                Icon::ArrowRight
                                            } else {
                                                Icon::ArrowLeft
                                            },
                                            p.ink_3,
                                        )
                                        .name(plan.rows[index].relative.clone())
                                        .into_row(),
                                )
                            })
                            .collect()
                    }),
                )
                .h(px(height)),
            );
        }
        body.child(self.footer(
            "Cancel",
            if both { "Send both ways" } else { verb(source) },
            false,
            cx,
        ))
    }
}
