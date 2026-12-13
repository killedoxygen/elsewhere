use super::*;
use crate::app::MAX_RESULTS;

impl Desktop {
    pub(super) fn search_results(&self, side: Side, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let Some(search) = &self.app.search else {
            return col().child("Search canceled.");
        };
        let pattern = search.pattern.clone();
        let mut body = col()
            .gap(px(8.))
            .child(detail(search.root.label(), p.ink_2))
            .child(label(format!("Names matching {}", search.pattern)).font_weight(STRONG));
        body = match &search.result {
            None => body.child("Searching subfolders…"),
            Some(Err(error)) => body.child(div().text_color(p.danger).child(format!("{error:#}"))),
            Some(Ok(matches)) if matches.is_empty() => body.child("No matching names."),
            Some(Ok(matches)) => {
                let mut rows = col().gap(px(2.));
                for (i, (node, kind)) in matches.iter().take(MAX_RESULTS).enumerate() {
                    let parent = node.parent();
                    let name = node.name().to_owned();
                    let item = row()
                        .gap(px(8.))
                        .h(px(46.))
                        .flex_none()
                        .px(px(6.))
                        .rounded(px(7.))
                        .hover(move |s| s.bg(p.hover))
                        .child(object(explorer::view::object_for(&name, *kind)))
                        .child(
                            col()
                                .flex_1()
                                .min_w_0()
                                .child(label(node.name().to_owned()))
                                .child(detail(parent.location().label(), p.ink_2)),
                        )
                        .child(detail("Show in folder", p.ink_2))
                        .tap(("find-match", i), cx, move |d| {
                            if parent.host() != d.app.node(side).host() {
                                return d.app.notice("Reconnect to the searched host first.");
                            }
                            d.dismiss();
                            if d.app.view.search == Some(side) {
                                d.clear_filter(side);
                            }
                            d.app.active = side;
                            d.app.apply(Action::Navigate(side, parent.location()));
                            let pane = d.app.pane_mut(side);
                            pane.reveal = Some((pane.generation, name.clone()));
                        });
                    rows = rows.child(item);
                }
                if matches.len() > MAX_RESULTS {
                    body=body.child(detail(format!("Showing the first {MAX_RESULTS} results. Refine the name to narrow the list."),p.ink_2));
                }
                body.child(
                    div()
                        .id("search-results")
                        .max_h(px((self.layout.height - 250.).min(380.)))
                        .overflow_y_scroll()
                        .child(rows),
                )
            }
        };
        body.child(
            row()
                .gap(px(8.))
                .justify_end()
                .child(button("Refine search", p).tap("refine", cx, move |d| {
                    d.ask(Dialog::Find(side), pattern.clone())
                }))
                .child(
                    button("Close", p)
                        .bg(p.pill)
                        .tap("close-search", cx, |d| d.dismiss()),
                ),
        )
    }
}
