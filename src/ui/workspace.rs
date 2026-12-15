//! Each pane owns a rail and a folder. Comparison temporarily shares a list.
mod complete;
mod corner;
mod find;
mod folder;
mod landing;
mod rail;
mod seam;
mod shelf;

pub(super) use corner::CORNER_CLEARANCE;
pub(super) use landing::Landing;
pub(super) use rail::{RAIL, RailMotion};

use super::*;
use explorer::view;

impl Desktop {
    /// The shelf, then for each side on show its rail and under it whatever the tab in
    /// front is showing. When comparing, the two sides share one list under both rails.
    pub(super) fn workspace(&mut self, w: &Window, cx: &mut Context<Self>) -> Div {
        self.rails
            .retain(|pane, _| self.layout.panes.iter().any(|(id, _)| id == pane));
        let l = &self.layout;
        let p = self.palette;
        let mut layout = row().size_full().relative().items_stretch();
        if l.shelf > 0. {
            // The shelf keeps its full internal measure as it is exposed.
            layout = layout.child(
                div()
                    .flex_none()
                    .w(px(l.shelf))
                    .h_full()
                    .overflow_hidden()
                    .child(self.shelf(cx)),
            );
        }
        let corner = (!self.view.shelf && self.placement.is_none() && !cx.has_active_drag())
            .then(|| self.settings_corner(cx));
        if let Some(page) = &self.settings {
            return layout.child(self.settings_page(page, cx)).children(corner);
        }
        let comparing = self.comparing();
        let mut rails = row().w_full().h(px(RAIL)).flex_none().bg(p.surface);
        let mut headings = row().w_full().flex_none();
        for (side, rect) in self.layout.panes.clone() {
            if !self.visible(side) {
                continue;
            }
            let width = rect.width;

            let id = self.app.folders.front(side).id;
            if comparing {
                rails = rails.child(self.rail(side, w, cx));
                headings = headings.child(
                    div()
                        .w(px(width))
                        .flex_none()
                        .child(view::headings(self, id, cx)),
                );
                continue;
            }
            let mut area = col()
                .id(("side", side.0))
                .min_h_0()
                .flex_1()
                .w(px(width))
                .overflow_hidden()
                .bg(p.surface);
            let stage = self.app.stage(id);
            if stage == Stage::Open && !self.searching(id) && self.editing.is_none() {
                for (button, nav) in [
                    (NavigationDirection::Back, explorer::folder::Nav::Back),
                    (NavigationDirection::Forward, explorer::folder::Nav::Forward),
                ] {
                    area = area.on_mouse_down(
                        MouseButton::Navigate(button),
                        cx.listener(move |d, _, w, cx| {
                            cx.stop_propagation();
                            d.focus.focus(w, cx);
                            d.apply(Action::History(side, nav));
                            cx.notify();
                        }),
                    );
                }
            }
            let area = area.when(
                !self.inline_picker(side) && matches!(stage, Stage::Asking | Stage::Opening),
                |area| {
                    let (field, margin) = self.page(side);
                    let room = width - field - margin;
                    area.relative().when(room >= 28., |area| {
                        area.child(kit::halftone_corner(
                            ("connection-paper", id),
                            p.accent_fill,
                            room,
                        ))
                    })
                },
            );
            let area = match stage {
                Stage::Asking => area.child(self.where_to(id, cx)),
                Stage::Opening => match self.app.login(id) {
                    Some(challenge) => area.child(
                        Reveal::Inline.show(("meeting", id), self.meeting(id, challenge, cx)),
                    ),
                    None => {
                        area.child(Reveal::Inline.show(("reaching", id), self.reaching(id, cx)))
                    }
                },
                Stage::Open if self.searching(id) => {
                    area.child(Reveal::Inline.show(("search", id), self.search_results(side, cx)))
                }
                Stage::Open => area
                    .child(view::headings(self, id, cx))
                    .child(div().flex_1().min_h_0().child(view::folder(self, id, cx)))
                    .children(self.typing(id)),
                Stage::Lost => area
                    .child(view::headings(self, id, cx))
                    .child(div().flex_1().min_h_0().child(view::folder(self, id, cx)))
                    .child(Reveal::Inline.show(("lost", id), self.lost(id, cx))),
            };
            layout = layout.child(
                col()
                    .absolute()
                    .left(px(rect.x))
                    .top(px(rect.y))
                    .w(px(width))
                    .h(px(rect.height))
                    .bg(p.surface)
                    .overflow_hidden()
                    .child(self.rail(side, w, cx))
                    .child(area),
            );
        }
        if comparing {
            layout = layout.child(
                col().flex_1().h_full().relative().child(rails).child(
                    col()
                        .flex_1()
                        .w_full()
                        .bg(p.surface)
                        .child(headings)
                        .child(Reveal::Inline.show("comparison", self.compare(cx))),
                ),
            );
        } else {
            for &divider in &self.layout.dividers {
                layout = layout.child(self.divider(divider, cx));
            }
        }
        layout
            .children(corner)
            .children(self.handoff_view())
            .children(self.placement_view(cx))
    }

    /// What is being typed to jump to a name, shown at the folder's foot while it lasts.
    fn typing(&self, id: TabId) -> Option<Div> {
        let p = self.palette;
        let typed = self.states.get(&id)?.typing()?;
        Some(
            row().absolute().right(px(12.)).bottom(px(12.)).child(
                Reveal::Hint.show(
                    ("typing", id),
                    row()
                        .h(px(24.))
                        .px(px(9.))
                        .rounded(px(6.))
                        .bg(p.pill)
                        .font_weight(STRONG)
                        .child(word(typed)),
                ),
            ),
        )
    }

    /// A host that stopped answering keeps its last listing, and says so under it.
    fn lost(&self, id: TabId, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let Some(tab) = self.app.folders.tab(id) else {
            return div();
        };
        let host = tab.host().unwrap_or_default().to_owned();
        let name = words::paths::host_label(&self.app.book, &host);
        let retrying = self.app.retrying(&host);
        let (say, qualify) = match &tab.ask.error {
            Some(error) => (format!("{name} did not come back."), error.clone()),
            None if self.app.crossing(&host) > 0 => (
                format!("{name} stopped answering."),
                "What was crossing will carry on when it is back.".into(),
            ),
            None => (
                format!("{name} stopped answering."),
                "This is how the folder looked when it was last read.".into(),
            ),
        };
        let mut foot = row()
            .flex_none()
            .w_full()
            .min_h(px(44.))
            .px(px(16.))
            .py(px(10.))
            .gap(px(10.))
            .border_t_1()
            .border_color(p.line)
            .child(self.sentence(say, qualify).flex_1());
        foot = if retrying {
            foot.child(detail("Trying again…", p.ink_3).flex_none())
        } else {
            foot.child(
                button("Reconnect", p)
                    .bg(p.pill)
                    .font_weight(STRONG)
                    .action(("reconnect", id), cx, Action::Reconnect(host)),
            )
        };
        foot
    }

    /// Say the thing, then qualify it in a quieter tone, as one run of text that wraps.
    pub(super) fn sentence(&self, say: impl Into<String>, qualify: impl Into<String>) -> Div {
        let (say, qualify) = (say.into(), qualify.into());
        let quiet = Hsla::from(self.palette.ink_3);
        let text = match (say.is_empty(), qualify.is_empty()) {
            (_, true) => say.clone(),
            (true, false) => qualify.clone(),
            (false, false) => format!("{say} {qualify}"),
        };
        let end = text.len();
        div()
            .line_height(px(20.))
            .child(StyledText::new(text).with_highlights([
                (
                    0..say.len(),
                    HighlightStyle {
                        font_weight: Some(STRONG),
                        ..Default::default()
                    },
                ),
                (
                    say.len()..end,
                    HighlightStyle {
                        color: Some(quiet),
                        ..Default::default()
                    },
                ),
            ]))
    }
}
