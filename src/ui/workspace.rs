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
pub(super) use find::FIND_HINT;
pub(super) use landing::Landing;
pub(super) use rail::RAIL;

use super::layout::Rect;
use super::*;
use explorer::view;

impl Desktop {
    /// The shelf, then for each side on show its rail and under it whatever the tab in
    /// front is showing. When comparing, the two sides share one list under both rails.
    pub(super) fn workspace(&mut self, w: &Window, cx: &mut Context<Self>) -> Div {
        self.first_tab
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
        let corner = self.settings_corner(w, cx);
        if let Some(page) = &self.settings {
            return layout.child(self.settings_page(page, cx)).children(corner);
        }
        let comparing = self.comparing();
        let mut rails = row().w_full().h(px(RAIL)).flex_none().bg(p.surface);
        let mut headings = row().w_full().flex_none();
        for (side, rect) in self.layout.panes.clone() {
            let width = rect.width;
            let id = self.app.folders.front(side).id;
            if comparing {
                rails = rails.child(self.rail(side, rect, cx));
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
            let area = match stage {
                Stage::Asking | Stage::Opening => {
                    let page = connect::PickerLayout::new(rect, self.app.folders.empty());
                    let room = width - page.width - page.inset;
                    let area = area.relative().when(room >= 28., |area| {
                        area.child(kit::halftone_corner(
                            ("connection-paper", id),
                            p.accent_fill,
                            room,
                        ))
                    });
                    match self.app.login(id) {
                        Some(challenge) => area.child(
                            Reveal::Inline
                                .show(("meeting", id), self.meeting(width, challenge, cx)),
                        ),
                        None => area.child(self.where_to(side, page, cx)),
                    }
                }
                Stage::Open if self.has_query(id) => area.child(self.search_results(side, cx)),
                Stage::Open | Stage::Lost => {
                    if self.searching(id) && !self.search_in_shelf(side) {
                        area = area.child(self.search_field(side, cx).mx(px(8.)).my(px(2.)));
                    } else {
                        area = area.child(view::headings(self, id, cx));
                    }
                    let area =
                        area.child(div().flex_1().min_h_0().child(view::folder(self, id, cx)));
                    if stage == Stage::Lost {
                        area.child(Reveal::Inline.show(("lost", id), self.lost(side, cx)))
                    } else {
                        area.children(self.typing(id))
                    }
                }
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
                    .child(self.rail(side, rect, cx))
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
    fn lost(&self, side: PaneId, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let tab = self.app.folders.front(side);
        let host = tab.host().unwrap_or_default();
        let name = words::paths::host_label(&self.app.book, host);
        let connecting = self.app.connecting_to(host);
        let error = tab.ask.error.as_deref();
        let (status, action) = if connecting || self.app.retrying(host) {
            (format!("Reconnecting to {name}…"), "Retry now")
        } else {
            let status = match error.map(words::errors::connecting) {
                None | Some("") => format!("Disconnected from {name}."),
                Some(reason) => reason.to_owned(),
            };
            (status, "Reconnect")
        };
        let rect = self.layout.rect(side);
        let at_corner = rect.x == 0. && rect.y + rect.height >= self.layout.height;
        let foot = row()
            .flex_none()
            .w_full()
            .min_h(px(44.))
            .px(px(16.))
            .when(at_corner, |s| s.pl(px(CORNER_CLEARANCE + metric::INSET)))
            .py(px(10.))
            .gap(px(10.))
            .border_t_1()
            .border_color(p.line)
            .child(
                label(status.clone())
                    .flex_1()
                    .id(("lost-status", tab.id))
                    .role(Role::Status)
                    .aria_label(status)
                    .hint_at(error.unwrap_or(host).to_owned(), p, Anchor::TopCenter),
            );
        let retry = button(action, p).bg(p.pill).font_weight(STRONG);
        if connecting {
            return foot.child(retry.opacity(0.45));
        }
        let reconnect = Action::Reconnect(host.to_owned());
        foot.child(
            retry
                .action(("reconnect", tab.id), cx, reconnect)
                .button_label(action),
        )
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
