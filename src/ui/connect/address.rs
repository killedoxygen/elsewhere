//! The field a tab asks its question in, and the sentence for an answer that did not work.
use super::*;
use kit::cap;

impl Desktop {
    pub(in crate::ui) fn address_field(&self, id: TabId, ready: bool, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let Some(tab) = self.app.folders.tab(id) else {
            return div();
        };
        let side = self.app.folders.side_of(id).unwrap_or(self.shown());
        let inline = self.inline_picker(side);
        let typing = self.editing == Some(Field::Address(id));
        let full = !tab.ask.address.trim().is_empty();
        let invalid = tab.ask.error.is_some();
        let enter = || {
            if inline {
                cap("↵", p)
            } else {
                kit::return_key(p)
            }
        };
        kit::address(p)
            .when(inline, |field| {
                field.h(px(metric::CONTROL)).pl(px(8.)).pr(px(6.))
            })
            .when(typing || invalid, |field| {
                kit::ring(
                    field,
                    if invalid {
                        p.danger
                    } else if inline {
                        kit::mix(p.well, p.focus, 0.6)
                    } else {
                        p.focus
                    },
                )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |d, _, _, cx| {
                    cx.stop_propagation();
                    d.app.folders.focus(side);
                    d.view.focus_address = Focus::Take;
                    cx.notify()
                }),
            )
            .child(glyph(Icon::Search, p.ink_2).size(px(20.)))
            .child(
                self.editor(
                    Field::Address(id),
                    &tab.ask.address,
                    if inline && self.layout.pane(side) < 390. {
                        "Host or alias"
                    } else {
                        "Host, alias or user@host"
                    },
                )
                .text_size(px(if inline { 13. } else { 14. })),
            )
            .when(full && !inline, |s| {
                s.child(control(Icon::Close, p).tap(
                    ("clear-address", id),
                    cx,
                    move |d: &mut Self| d.reset_address(id, ""),
                ))
            })
            .when(ready || full, |s| {
                s.child(
                    enter()
                        .tap(("go", id), cx, move |d: &mut Self| d.go(id, None, false))
                        .tooltip(hint("Go there", p)),
                )
            })
            .when(!(ready || full), |s| s.child(enter().opacity(0.5)))
    }

    /// Why the last answer did not get there: a sentence, the line the transport gave for
    /// whoever asks, and one way to try again.
    pub(super) fn connection_problem(&self, id: TabId, raw: &str, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let Some(tab) = self.app.folders.tab(id) else {
            return div();
        };
        let address = tab.ask.address.clone();
        let reason = words::errors::connecting(raw);
        let expanded = tab.ask.details;
        let invalid = engine::address::Request::parse(&address).is_err();
        let (say, qualify) = if invalid {
            ("That is not an address".to_owned(), raw.to_owned())
        } else if reason.is_empty() {
            (
                format!("Couldn’t get to {address}"),
                raw.lines().next().unwrap_or(raw).to_owned(),
            )
        } else {
            (format!("Couldn’t get to {address}"), reason.to_owned())
        };
        let mut feedback = col()
            .mt(px(10.))
            .mb(px(4.))
            .px(px(10.))
            .flex_none()
            .gap(px(8.));
        feedback = feedback.child(self.sentence(say, qualify));
        if !invalid {
            feedback = feedback.child(
                row()
                    .gap(px(6.))
                    .child(
                        button("Try again", p)
                            .bg(p.pill)
                            .font_weight(STRONG)
                            .action(("retry", id), cx, Action::Connect(id, address)),
                    )
                    .when(!reason.is_empty(), |r| {
                        r.child(
                            button(
                                if expanded {
                                    "Hide what it said"
                                } else {
                                    "What it said"
                                },
                                p,
                            )
                            .tap(
                                ("said", id),
                                cx,
                                move |d: &mut Self| {
                                    if let Some(tab) = d.app.folders.tab_mut(id) {
                                        tab.ask.details = !expanded
                                    }
                                },
                            ),
                        )
                    }),
            );
        }
        if expanded && !reason.is_empty() {
            feedback = feedback.child(
                div()
                    .id(("raw-error", id))
                    .max_h(px((self.layout.height * 0.14).min(110.)))
                    .overflow_y_scroll()
                    .text_size(px(12.))
                    .text_color(p.ink_3)
                    .child(raw.to_owned()),
            );
        }
        feedback
    }
}
