//! The field a tab asks its question in, and the sentence for an answer that did not work.
use super::*;

impl Desktop {
    pub(super) fn address_field(
        &self,
        id: TabId,
        ready: bool,
        layout: &PickerLayout,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = self.palette;
        let Some(tab) = self.app.folders.tab(id) else {
            return div();
        };
        let side = self.app.folders.side_of(id).unwrap_or(self.shown());
        let typing = self.editing == Some(Field::Address(id));
        let full = !tab.ask.address.trim().is_empty();
        let invalid = tab.ask.error.is_some();
        let (field, placeholder) = if layout.welcome {
            let field = kit::address(p).when(typing || invalid, |field| {
                kit::ring(field, if invalid { p.danger } else { p.focus })
            });
            (field, ADDRESS_HINT)
        } else {
            let fill = if p.dark {
                kit::mix(p.well, p.surface, 0.30)
            } else {
                kit::mix(p.well, p.pill, 0.25)
            };
            let field = kit::address(p)
                .bg(fill)
                .mx(px(layout::FIELD_INSET))
                .h(px(layout.field_height))
                .rounded(px(layout.field_height / 2.))
                .pl(px(7.))
                .pr(px(4.))
                .gap(px(7.));
            (
                field,
                if layout.width < 320. {
                    "Host or alias"
                } else {
                    ADDRESS_HINT
                },
            )
        };
        // Resizing an active tab should never reset its selection or caret.
        if typing && self.input.read(cx).hint != placeholder {
            self.input.update(cx, |input, cx| {
                input.hint = placeholder;
                cx.notify();
            });
        }
        let mark = if !layout.welcome && invalid {
            glyph(Icon::Warning, p.danger)
        } else {
            glyph(Icon::Search, if typing { p.ink } else { p.ink_2 })
        };
        let enter = kit::return_key(p).when(!layout.welcome, |key| {
            let size = layout.field_height - 8.;
            key.size(px(size)).rounded(px(size / 2.))
        });
        field
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |d, _, _, cx| {
                    cx.stop_propagation();
                    d.app.folders.focus(side);
                    d.view.focus_address = Focus::Take;
                    cx.notify()
                }),
            )
            .child(mark.size(px(20.)))
            .child(
                self.editor(Field::Address(id), &tab.ask.address, placeholder)
                    .text_size(px(if layout.welcome { 14. } else { 13. })),
            )
            .when(full, |s| {
                s.child(
                    control(Icon::Close, p)
                        .tap(("clear-address", id), cx, move |d: &mut Self| {
                            d.reset_address(id, "")
                        })
                        .role(Role::Button)
                        .aria_label("Clear address")
                        .tooltip(hint("Clear address   Esc", p)),
                )
            })
            .map(|s| {
                if ready || full {
                    s.child(
                        enter
                            .tap(("go", id), cx, move |d: &mut Self| d.go(id, None, false))
                            .role(Role::Button)
                            .aria_label("Go there")
                            .tooltip(hint("Go there", p)),
                    )
                } else {
                    s.child(enter.opacity(0.5))
                }
            })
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
