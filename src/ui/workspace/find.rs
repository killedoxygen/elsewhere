//! A search belongs to the tab that started it. Only visible matches get rows.
use super::*;

impl Desktop {
    pub(in crate::ui) fn look_below(&mut self, side: PaneId, query: &str) {
        let pattern = if query.contains(['*', '?', '[']) {
            query.to_owned()
        } else {
            format!("*{query}*")
        };
        let Ok(pattern) = glob::Pattern::new(&pattern) else {
            return self
                .app
                .notice("That pattern can’t be read. Check its brackets.");
        };
        self.dismiss();
        self.close_fields();
        self.app.folders.focus(side);
        self.app.pane_mut(side).clear_selection();
        self.match_index = 0;
        self.matches = Default::default();
        self.app.find(side, pattern);
    }

    pub(in crate::ui) fn searching(&self, id: TabId) -> bool {
        self.app.search.as_ref().is_some_and(|s| s.tab == id)
    }

    fn reveal_match(&mut self, side: PaneId, i: usize) {
        let Some(search) = self.app.search.as_ref() else {
            return;
        };
        if search.tab != self.app.folders.front(side).id {
            return;
        }
        let Some((node, entry)) = search.rows.get(i) else {
            return;
        };
        let action = Action::Reveal(side, node.parent().location(), entry.name.clone());
        self.app.search = None;
        self.app.folders.focus(side);
        self.apply(action)
    }

    pub(in crate::ui) fn match_key(&mut self, side: PaneId, key: &str, command: bool) {
        let Some(search) = &self.app.search else {
            return;
        };
        match key {
            "escape" => self.app.search = None,
            "enter" => self.reveal_match(side, self.match_index),
            "up" | "down" if !search.rows.is_empty() => {
                self.match_index = if key == "up" {
                    self.match_index.saturating_sub(1)
                } else {
                    (self.match_index + 1).min(search.rows.len() - 1)
                };
                self.matches
                    .scroll_to_item(self.match_index, ScrollStrategy::Nearest);
            }
            "f" if command => self.ask(Dialog::Find(side), search.pattern.clone()),
            _ => (),
        }
    }

    pub(super) fn search_results(&self, side: PaneId, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let Some(search) = &self.app.search else {
            return div();
        };
        let id = search.tab;
        let count = search.rows.len();
        let scanned = search.scanned;
        let plural = if scanned == 1 { "folder" } else { "folders" };
        let pattern = search.pattern.clone();
        let mut status = format!("{count} found in {scanned} {plural}");
        if search.result.is_none() {
            status.push_str(" so far")
        }
        let close = control(Icon::Close, p)
            .tap("leave-search", cx, |d: &mut Self| d.app.search = None)
            .tooltip(hint("Back to folder", p));
        let header = row()
            .flex_none()
            .gap(px(8.))
            .px(px(10.))
            .min_h(px(36.))
            .border_b_1()
            .border_color(p.line)
            .child(
                row()
                    .flex_1()
                    .min_w_0()
                    .gap(px(5.))
                    .cursor_pointer()
                    .child(glyph(Icon::Search, p.ink_3))
                    .child(label(pattern.clone()).min_w_0().truncate())
                    .tap("refine", cx, move |d: &mut Self| {
                        d.ask(Dialog::Find(side), pattern.clone())
                    }),
            )
            .child(detail(status, p.ink_3).flex_none())
            .child(close);
        let mut body = col().size_full().child(header);
        if let Some(Err(e)) = &search.result {
            body = body.child(
                div()
                    .px(px(12.))
                    .py(px(8.))
                    .child(self.sentence("Search stopped.", format!("{e:#}"))),
            );
        }
        let root = search.root.location().label();
        let here = search.root.host().is_none();
        let rows = uniform_list(
            ("search-results", id),
            count,
            cx.processor(move |d, range: std::ops::Range<usize>, _, cx| {
                let Some(results) = d.app.search.as_ref().filter(|s| s.tab == id) else {
                    return Vec::new();
                };
                range
                    .filter_map(|i| {
                        let (node, entry) = results.rows.get(i)?;
                        let at = node.parent().location().label();
                        let inside = at
                            .strip_prefix(&root)
                            .unwrap_or(&at)
                            .trim_start_matches(['/', '\\']);
                        let icon = explorer::view::object_for(&entry.name, entry.kind, here);
                        Some(
                            kit::line(p)
                                .object(icon)
                                .name(entry.name.clone())
                                .note((!inside.is_empty()).then(|| format!("in {inside}").into()))
                                .selected(i == d.match_index, d.app.folders.active == side)
                                .into_row()
                                .tap(("found", i), cx, move |d: &mut Self| {
                                    if d.searching(id) {
                                        d.reveal_match(side, i)
                                    }
                                })
                                .tooltip(hint(node.location().label(), p)),
                        )
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.matches)
        .flex_1()
        .min_h_0()
        .w_full();
        body.child(rows)
    }
}
