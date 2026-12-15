//! The field a tab asks its question in, and the sentence for an answer that did not work.
use super::*;

impl Desktop {
    pub(super) fn address_field(
        &self,
        id: TabId,
        ready: bool,
        slow: Option<&str>,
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
        if let Some(host) = slow {
            return self.connecting_field(field, id, host, layout, cx);
        }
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
                        .when(!layout.welcome, |button| button.size(px(24.)))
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

    /// A slow host borrows the address field without moving the results below it.
    fn connecting_field(
        &self,
        field: Div,
        id: TabId,
        host: &str,
        layout: &PickerLayout,
        cx: &Context<Self>,
    ) -> Div {
        let p = self.palette;
        let name = words::paths::host_label(&self.app.book, host);
        let status = format!("Connecting to {name}");
        let cancel = row()
            .flex_none()
            .h(px(layout.field_height - 6.))
            .rounded_full()
            .px(px(9.))
            .gap(px(6.))
            .bg(p.pill)
            .hover(move |s| s.bg(p.raised_hover))
            .child(detail("Cancel", p.ink).font_weight(STRONG))
            .when(layout.width >= 360., |s| s.child(kit::cap("Esc", p)))
            .action(("cancel-open", id), cx, Action::CancelConnect(id))
            .role(Role::Button)
            .aria_label("Cancel connection")
            .aria_keyshortcuts("Escape")
            .tooltip(hint("Cancel connection   Esc", p));
        field.child(
            Reveal::Hint.show(
                ("connecting", id),
                row()
                    .w_full()
                    .gap(px(7.))
                    .child(glyph(Icon::Clock, p.ink_2).size(px(20.)))
                    .child(
                        label(status.clone())
                            .flex_1()
                            .id(("connection-status", id))
                            .role(Role::Status)
                            .aria_label(status)
                            .tooltip(hint(host.to_owned(), p)),
                    )
                    .child(cancel),
            ),
        )
    }

    /// Keep the address editable. Transport diagnostics are available on request.
    pub(super) fn connection_problem(&self, id: TabId, raw: &str, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let Some(tab) = self.app.folders.tab(id) else {
            return div();
        };
        let address = tab.ask.address.clone();
        let reason = words::errors::connecting(raw);
        let expanded = tab.ask.details;
        let feedback = col().mt(px(9.)).px(px(10.)).flex_none().gap(px(6.));
        if Request::parse(&address).is_err() {
            return feedback.child(self.sentence("Check the address", raw));
        }
        let toggle = if expanded { "Hide details" } else { "Details" };
        let summary = self
            .sentence("Couldn’t connect", reason)
            .id(("connection-error-message", id))
            .role(Role::Alert)
            .aria_label(format!("Couldn’t connect to {address}. {reason}"));
        let actions = row()
            .gap(px(4.))
            .child(
                kit::secondary("Try again", p)
                    .action(("retry", id), cx, Action::Connect(id, address))
                    .role(Role::Button)
                    .aria_label("Try again"),
            )
            .child(
                button(toggle, p)
                    .text_color(p.ink_2)
                    .tap(("details", id), cx, move |d: &mut Self| {
                        if let Some(tab) = d.app.folders.tab_mut(id) {
                            tab.ask.details = !expanded
                        }
                    })
                    .role(Role::Button)
                    .aria_label(toggle)
                    .aria_expanded(expanded),
            );
        let mut feedback = feedback.child(summary).child(actions);
        if expanded {
            let side = self.app.folders.side_of(id).unwrap_or(self.shown());
            let height = self.layout.rect(side).height;
            feedback = feedback.child(
                div()
                    .id(("raw-error", id))
                    .max_h(px((height * 0.14).min(110.)))
                    .overflow_y_scroll()
                    .text_size(px(12.))
                    .text_color(p.ink_2)
                    .child(raw.to_owned()),
            );
        }
        feedback
    }
}
