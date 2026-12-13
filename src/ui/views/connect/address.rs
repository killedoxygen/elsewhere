use super::*;

impl Desktop {
    pub(in crate::ui::views) fn reset_address(&mut self, value: &str) {
        let v = &mut self.app.view;
        v.address = value.to_owned();
        v.connect.local = false;
        v.connect.cursor = None;
        v.connect.details = false;
        v.connection_error = None;
        v.connect.focus = Focus::Take;
        self.choices.set_offset(Point::default());
    }

    pub(super) fn address_bar(
        &self,
        page: bool,
        selected: Option<usize>,
        cx: &Context<Self>,
    ) -> Div {
        let p = self.palette;
        let address = self.app.view.address.trim();
        let roomy = page && self.layout.height >= 550.;
        let full = !address.is_empty();
        let ready = selected.is_some() || full;
        let input = field(p)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|d, _, _, cx| {
                    if d.app.view.connect.local {
                        d.app.view.connect.local = false;
                        d.app.view.connect.focus = Focus::Take;
                        cx.notify();
                    }
                }),
            )
            .bg(p.raised)
            .border_color(if self.app.view.connection_error.is_some() {
                p.danger
            } else {
                p.ink_4
            })
            .rounded(px(9.))
            .h(px(if roomy { 46. } else { 40. }))
            .pl(px(10.))
            .pr(px(6.))
            .gap(px(6.))
            .child(glyph(Icon::Host, p.ink_3).size(px(22.)))
            .child(
                self.editor(Field::Address, &self.app.view.address)
                    .text_size(px(if roomy { 14. } else { 13. })),
            )
            .when(full, |s| {
                s.child(control(Icon::Close, p).tap("clear-address", cx, |d| d.reset_address("")))
            });
        let height = px(if roomy { 32. } else { 28. });
        if ready {
            input.child(
                primary("Connect", p)
                    .px(px(13.))
                    .h(height)
                    .tap("connect", cx, |d| d.go(None, false)),
            )
        } else {
            input.child(
                button("Connect", p)
                    .px(px(13.))
                    .h(height)
                    .font_weight(STRONG)
                    .bg(p.pill)
                    .text_color(p.ink_3),
            )
        }
    }

    pub(super) fn connection_problem(&self, raw: &str, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let reason = model::errors::connecting(raw);
        let expanded = self.app.view.connect.details;
        let invalid = crate::destination::Request::parse(&self.app.view.address).is_err();
        let title = if invalid {
            "Check the address"
        } else {
            "Couldn’t connect"
        };
        let mut feedback = col().mt(px(8.)).flex_none().child(
            row()
                .gap(px(4.))
                .child(glyph(Icon::Warning, p.danger))
                .child(label(title).font_weight(STRONG).flex_1())
                .when(!invalid, |s| {
                    s.child(
                        button(if expanded { "Hide details" } else { "Details" }, p).tap(
                            "error-info",
                            cx,
                            move |d| d.app.view.connect.details = !expanded,
                        ),
                    )
                    .child(button("Try again", p).bg(p.pill).action(
                        "retry",
                        cx,
                        Action::Connect(self.app.view.address.clone()),
                    ))
                }),
        );
        if !reason.is_empty() {
            feedback = feedback.child(
                div()
                    .text_size(px(12.))
                    .text_color(p.ink_2)
                    .pl(px(28.))
                    .child(reason),
            );
        }
        if invalid || expanded {
            feedback = feedback.child(
                div()
                    .id("raw-error")
                    .max_h(px((self.layout.height * 0.12).min(100.)))
                    .overflow_y_scroll()
                    .px(px(8.))
                    .py(px(6.))
                    .text_size(px(12.))
                    .text_color(p.ink_2)
                    .child(raw.to_owned()),
            );
        }
        feedback.mb(px(8.))
    }
}
