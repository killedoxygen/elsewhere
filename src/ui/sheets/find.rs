//! Looking below a folder for names that match, and going to what was found.
use super::*;
use crate::model::MAX_RESULTS;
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
        let (say, qualify) = match &search.result {
            None => (
                format!("Looking below {below}"),
                format!("for {pattern}. What is found shows here."),
            ),
            Some(Err(error)) => (
                format!("Couldn’t look below {below}."),
                format!("{error:#}"),
            ),
            Some(Ok(found)) if found.is_empty() => (
                format!("Nothing below {below} matches {pattern}."),
                String::new(),
            ),
            Some(Ok(found)) if found.len() > MAX_RESULTS => (
                format!("More than {MAX_RESULTS} found below {below}."),
                "These are the first. Say more of the name to narrow it down.".to_owned(),
            ),
            Some(Ok(found)) => (
                format!("{} found below {below}.", found.len()),
                String::new(),
            ),
        };
        let mut body = col().gap(px(10.)).child(self.sentence(say, qualify));
        if let Some(Ok(found)) = &search.result
            && !found.is_empty()
        {
            let mut rows = col();
            for (i, (node, kind)) in found.iter().take(MAX_RESULTS).enumerate() {
                let parent = node.parent();
                let name = node.name().to_owned();
                // Where it is, said from the folder that was searched.
                let inside = match (parent.location().label(), root.location().label()) {
                    (at, top) if at == top => String::new(),
                    (at, top) => at
                        .strip_prefix(&top)
                        .map(|rest| format!("in {}", rest.trim_start_matches(['/', '\\'])))
                        .unwrap_or(at),
                };
                let here = self.app.folders.front(side).is_here();
                let icon = if *kind == Kind::Folder && here {
                    Icon::LocalFolder
                } else {
                    explorer::view::object_for(&name, *kind)
                };
                let host = root.host().map(str::to_owned);
                rows = rows.child(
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
                            if front.host().map(str::to_owned) != host {
                                return d
                                    .app
                                    .notice("The folder that was searched is no longer in front.");
                            }
                            d.dismiss();
                            if d.view.filter == Some(side) {
                                d.clear_filter(side);
                            }
                            d.app.folders.active = side;
                            d.apply(Action::Reveal(side, parent.location(), name.clone()));
                        }),
                );
            }
            body = body.child(
                div()
                    .id("search-results")
                    .mx(px(-4.))
                    .max_h(px((self.layout.height - 210.).min(420.)))
                    .overflow_y_scroll()
                    .child(rows),
            );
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
