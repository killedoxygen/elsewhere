//! Looking below a folder for names that match, and going to what was found.
use super::*;
use gpui::uniform_list;
use kit::object;

impl Desktop {
    /// Start looking below the folder in front on one side.
    pub(in crate::ui) fn look_below(&mut self, side: Side, pattern: &str) {
        // Plain words are looked for anywhere in a name.
        let pattern = if pattern.contains(['*', '?', '[']) {
            pattern.to_owned()
        } else {
            format!("*{pattern}*")
        };
        match glob::Pattern::new(&pattern) {
            Ok(pattern) => {
                self.ask(Dialog::Results(side), "");
                self.app.find(side, pattern)
            }
            Err(_) => self
                .app
                .notice("That pattern can’t be read. Check its brackets."),
        }
    }

    pub(super) fn search_results(&self, side: Side, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let Some(search) = &self.app.search else {
            return col().child(self.sentence("The search was stopped.", ""));
        };
        let pattern = search.pattern.clone();
        let root = search.root.clone();
        let below = root.location().leaf();
        let count = search.rows.len();
        let scanned = search.scanned;
        let progress = match &search.result {
            None => format!("Looking below {below}"),
            Some(Ok(())) => format!("Searched below {below}"),
            Some(Err(e)) => format!("Stopped looking below {below}. {e:#}"),
        };
        let summary = format!(
            "{count} found in {scanned} {}",
            if scanned == 1 { "folder" } else { "folders" }
        );
        let mut body = col().gap(px(10.)).child(self.sentence(summary, progress));
        if count > 0 {
            let id = search.tab;
            let rows = uniform_list(
                "search-results",
                count,
                cx.processor(move |d, range: std::ops::Range<usize>, _, cx| {
                    let Some(results) = d.app.search.as_ref().filter(|s| s.tab == id) else {
                        return Vec::new();
                    };
                    range
                        .filter_map(|i| {
                            let (node, entry) = results.rows.get(i)?;
                            let kind = entry.kind;
                            let parent = node.parent();
                            let name = node.name().to_owned();
                            // Where it is, said from the folder that was searched.
                            let inside = match (parent.location().label(), root.location().label())
                            {
                                (at, top) if at == top => String::new(),
                                (at, top) => at
                                    .strip_prefix(&top)
                                    .map(|rest| {
                                        format!("in {}", rest.trim_start_matches(['/', '\\']))
                                    })
                                    .unwrap_or(at),
                            };
                            let here = root.host().is_none();
                            let icon = if kind == Kind::Folder && here {
                                Icon::LocalFolder
                            } else {
                                explorer::view::object_for(&name, kind)
                            };

                            Some(
                                row()
                                    .gap(px(8.))
                                    .h(px(metric::ROW))
                                    .flex_none()
                                    .px(px(4.))
                                    .rounded(px(6.))
                                    .hover(move |s| s.bg(p.hover))
                                    .child(object(icon))
                                    .child(label(name.clone()).flex_shrink_0().max_w_full())
                                    .child(label(inside).flex_1().text_color(p.ink_3))
                                    .tap(("found", i), cx, move |d: &mut Self| {
                                        let front = d.app.folders.front(side);
                                        if front.id != id {
                                            return d
                                    .app
                                    .notice("The folder that was searched is no longer in front.");
                                        }
                                        d.dismiss();
                                        if d.view.filter == Some(side) {
                                            d.clear_filter(side);
                                        }
                                        d.app.folders.active = side;
                                        d.apply(Action::Reveal(
                                            side,
                                            parent.location(),
                                            name.clone(),
                                        ));
                                    }),
                            )
                        })
                        .collect()
                }),
            )
            .w_full()
            .h(px((count as f32 * metric::ROW)
                .min((self.layout.height - 210.).clamp(metric::ROW, 420.))));
            body = body.child(rows);
        }
        body.child(
            row()
                .gap(px(6.))
                .pt(px(4.))
                .justify_end()
                .child(
                    button("Look for something else", p)
                        .bg(p.pill)
                        .font_weight(STRONG)
                        .tap("refine", cx, move |d: &mut Self| {
                            d.ask(Dialog::Find(side), pattern.trim_matches('*').to_owned())
                        }),
                )
                .child(primary("Done", p).tap("close-search", cx, Self::dismiss)),
        )
    }
}
