//! Type in the sidebar while the owning tab shows virtualized matches.
use super::*;

pub(in crate::ui) const FIND_HINT: &str = "Search files";

impl Desktop {
    pub(in crate::ui) fn open_search(&mut self, side: PaneId) {
        if !self.app.listing(side) || self.comparing() {
            return;
        }
        self.close_fields();
        self.view.transfers = false;
        self.app.folders.focus(side);
        self.view.focus_find = Focus::TakeAndSelect;
        if !self.searching(self.app.folders.front(side).id) {
            self.refine_search(side, String::new());
        }
    }

    pub(in crate::ui) fn search_filter(&mut self, side: PaneId) {
        let text = self.app.pane(side).search.clone();
        self.open_search(side);
        self.refine_search(side, text);
    }

    pub(in crate::ui) fn refine_search(&mut self, side: PaneId, text: String) {
        self.match_index = 0;
        self.matches = Default::default();
        self.app.find(side, text);
    }

    pub(in crate::ui) fn close_search(&mut self, side: PaneId) {
        if self.searching(self.app.folders.front(side).id) {
            self.app.search = None;
        }
    }

    pub(in crate::ui) fn searching(&self, id: TabId) -> bool {
        self.app.search.as_ref().is_some_and(|s| s.tab == id)
    }

    pub(super) fn has_query(&self, id: TabId) -> bool {
        self.app
            .search
            .as_ref()
            .is_some_and(|s| s.tab == id && !s.query.trim().is_empty())
    }

    pub(super) fn search_in_shelf(&self, side: PaneId) -> bool {
        self.view.shelf && !self.view.transfers && self.shown() == side
    }

    pub(super) fn search_field(&self, side: PaneId, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let id = self.app.folders.front(side).id;
        let active = self.editing == Some(Field::Find(id));
        let search = self.app.search.as_ref().filter(|s| s.tab == id);
        let text = search.map_or("", |s| s.query.as_str());
        let field = kit::address(p)
            .h(px(32.))
            .gap(px(kit::line::GAP))
            .px(px(kit::line::EDGE))
            .rounded(px(kit::radius::FIELD))
            .when(active, |s| kit::ring(s, p.focus))
            .child(glyph(Icon::Search, p.ink_2))
            .child(
                self.editor(Field::Find(id), text, FIND_HINT)
                    .when(text.is_empty(), |editor| editor.ml(px(-Input::HINT_INSET))),
            );
        if !self.app.listing(side) || self.comparing() {
            return field.opacity(0.45);
        }
        let field = field.when(search.is_some(), |s| {
            s.child(
                control(Icon::Close, p)
                    .size(px(24.))
                    .tap(("leave-search", id), cx, move |d: &mut Self| {
                        d.close_search(side)
                    })
                    .button_label("Close search"),
            )
        });
        row()
            .h(px(32.))
            .flex_none()
            .when(!self.search_in_shelf(side), |r| {
                // Leave the same room for progress, a count or an empty result.
                r.w(px((self.layout.rect(side).width - 118.).clamp(100., 420.)))
            })
            .child(
                field
                    .flex_1()
                    .min_w_0()
                    .tap(("find", id), cx, move |d: &mut Self| {
                        if !active {
                            d.open_search(side)
                        }
                    })
                    .cursor_text()
                    .button_label(Cmd::Find.title())
                    .when(!active, |field| {
                        field.hint(self.keys("Search this folder and subfolders", Cmd::Find), p)
                    }),
            )
    }

    fn reveal_match(&mut self, side: PaneId, i: usize) {
        let Some(search) = self.app.search.as_ref() else {
            return;
        };
        if search.tab != self.app.folders.front(side).id {
            return;
        }
        let Some(hit) = search.rows.get(i) else {
            return;
        };
        let action = Action::Reveal(side, (*hit.parent).clone(), hit.name.clone());
        self.app.folders.focus(side);
        self.apply(action)
    }

    pub(in crate::ui) fn match_key(&mut self, side: PaneId, key: &str) -> bool {
        let Some(search) = &self.app.search else {
            return false;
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
            _ => return false,
        }
        true
    }

    pub(super) fn search_results(&self, side: PaneId, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let Some(search) = &self.app.search else {
            return div();
        };
        let id = search.tab;
        let count = search.rows.len();
        let status = match &search.result {
            Some(Err(e)) => format!("{e}"),
            None if search.scanned == 0 => "Searching…".to_owned(),
            None if count == 0 => format!(
                "{} searched…",
                kit::format::count(search.scanned, "folder", "folders")
            ),
            None => format!(
                "{} · Searching…",
                kit::format::count(count, "match", "matches")
            ),
            Some(Ok(_)) if count == 0 => "No matches".to_owned(),
            Some(Ok(_)) => kit::format::count(count, "match", "matches"),
        };
        let in_shelf = self.search_in_shelf(side);
        let pane = self.app.pane(side);
        let header = row()
            .flex_none()
            .justify_between()
            .gap(px(8.))
            .pr(px(14.))
            .pl(px(if in_shelf { 16. } else { 8. }))
            .h(px(if in_shelf { metric::CAPTIONS } else { 36. }))
            .child(if in_shelf {
                caption(
                    format!("Results in {}", words::crumbs::name(&pane.path, &pane.home)),
                    p,
                )
            } else {
                self.search_field(side, cx)
            })
            .child(
                caption(status.clone(), p)
                    .id(("found-count", id))
                    .role(Role::Status)
                    .aria_label(status),
            );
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
                        let hit = results.rows.get(i)?;
                        let at = hit.parent.label();
                        let inside = at
                            .strip_prefix(&root)
                            .unwrap_or(&at)
                            .trim_start_matches(['/', '\\']);
                        let icon = explorer::view::object_for(&hit.name, hit.kind, here);
                        Some(kit::slot(
                            kit::line(p)
                                .object(icon)
                                .name(hit.name.clone())
                                .note((!inside.is_empty()).then(|| format!("in {inside}").into()))
                                .selected(i == d.match_index, d.app.folders.active == side)
                                .into_row()
                                .tap(("found", i), cx, move |d: &mut Self| {
                                    if d.searching(id) {
                                        d.reveal_match(side, i)
                                    }
                                })
                                .button_label(format!("Reveal {}", hit.name))
                                .aria_selected(i == d.match_index)
                                .hint(hit.parent.child(&hit.name).label(), p),
                        ))
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.matches)
        .pt(px(4.))
        .flex_1()
        .min_h_0()
        .w_full();
        col().size_full().child(header).child(rows)
    }
}
