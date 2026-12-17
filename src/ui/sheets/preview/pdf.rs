use super::*;

impl Desktop {
    // Keep document passwords out of the regular prompt and SSH login buffers.
    pub(in crate::ui) fn sync_pdf_password(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let side = match self.view.dialog {
            Some(Dialog::Versions(_, side)) => Some(side),
            Some(Dialog::Preview(..)) => Some(Side::Left),
            _ => None,
        };
        let Some(Preview::LockedPdf(token, ..)) = side.map(|s| &self.app.preview[s as usize])
        else {
            self.pdf_password = None;
            return false;
        };
        self.editing = None;
        if self.pdf_password.as_ref().is_none_or(|(id, _)| id != token) {
            let field = cx.new(|cx| {
                let mut field = Input::new(true, self.palette, cx);
                field.hint = "PDF password";
                field.focus.focus(w, cx);
                field
            });
            self.pdf_password = Some((*token, field));
        }
        true
    }

    pub(in crate::ui::sheets) fn unlock_pdf(&mut self, cx: &mut Context<Self>) {
        if let Some((token, field)) = self.pdf_password.take() {
            let password = field.update(cx, |input, _| input.take_secret());
            self.app.unlock_pdf(token, password);
        }
    }

    pub(super) fn locked_pdf(
        &self,
        side: Side,
        token: u64,
        failed: bool,
        cx: &Context<Self>,
    ) -> Div {
        let p = self.palette;
        let message = if failed {
            "Incorrect PDF password. Try again."
        } else {
            "This PDF needs a password."
        };
        let body = col().gap(px(8.)).child(label(message));
        let Some((_, input)) = self.pdf_password.as_ref().filter(|(id, _)| *id == token) else {
            return body.child(button("Enter password", p).tap(
                ("pdf-password", side as usize),
                cx,
                move |d: &mut Self| d.focus_pdf(side),
            ));
        };
        body.child(
            row()
                .gap(px(8.))
                .child(
                    kit::ring(kit::address(p), p.focus)
                        .flex_1()
                        .child(input.clone()),
                )
                .child(
                    primary("Unlock", p)
                        .id("unlock-pdf")
                        .cursor_pointer()
                        .on_click(cx.listener(|d, _, _, cx| {
                            d.unlock_pdf(cx);
                            cx.notify();
                        })),
                ),
        )
    }

    fn focus_pdf(&mut self, side: Side) {
        if let Some(Dialog::Versions(_, active)) = &mut self.view.dialog {
            *active = side;
        }
    }

    pub(super) fn pdf_view(
        &self,
        side: Side,
        height: f32,
        key: &'static str,
        cx: &Context<Self>,
    ) -> Div {
        let Preview::Pdf(pdf) = &self.app.preview[side as usize] else {
            unreachable!()
        };
        let p = self.palette;
        let mut area = col()
            .h(px((height - 38.).max(40.)))
            .flex_none()
            .bg(p.field)
            .rounded(px(kit::radius::FIELD))
            .overflow_hidden();
        if let Some(image) = pdf.image() {
            let frame = img(image.clone())
                .size_full()
                .object_fit(ObjectFit::Contain);
            if pdf.fit_width {
                let size = image.size(0);
                let ratio = size.width.0 as f32 / size.height.0 as f32;
                area = area.child(
                    col()
                        .id((key, pdf.page as usize))
                        .size_full()
                        .overflow_y_scroll()
                        .child(div().w_full().aspect_ratio(ratio).flex_none().child(frame)),
                );
            } else {
                area = area.p(px(8.)).child(frame);
            }
        } else {
            area = area
                .items_center()
                .justify_center()
                .child(caption(pdf.status(), p));
        }
        let area = area
            .id(key)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |d, _, _, cx| {
                    d.focus_pdf(side);
                    cx.notify();
                }),
            )
            .when(!pdf.fit_width, |s| {
                s.on_scroll(cx.listener(move |d, e: &ScrollEvent, _, cx| {
                    let delta = e.delta.pixel_delta(px(80.)).y;
                    if delta != px(0.) {
                        d.focus_pdf(side);
                        if let Preview::Pdf(pdf) = &mut d.app.preview[side as usize] {
                            pdf.wheel(delta.into());
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
            });
        let step =
            |icon, id: &'static str, key: &'static str, text: &'static str, enabled: bool| {
                control(icon, p)
                    .when(!enabled, |b| b.opacity(0.35))
                    .tap((id, side as usize), cx, move |d: &mut Self| {
                        d.focus_pdf(side);
                        if let Preview::Pdf(pdf) = &mut d.app.preview[side as usize] {
                            pdf.key(key);
                        }
                    })
                    .button_label(text)
                    .hint(text, p)
            };
        let current = match pdf.jump.as_deref() {
            None => (pdf.page + 1).to_string(),
            Some("") => "…".into(),
            Some(digits) => digits.to_owned(),
        };
        let number = button(current, p)
            .min_w(px(38.))
            .bg(p.field)
            .when(pdf.jump.is_some(), |s| kit::ring(s, p.focus))
            .tap(("pdf-jump", side as usize), cx, move |d: &mut Self| {
                d.focus_pdf(side);
                if let Preview::Pdf(pdf) = &mut d.app.preview[side as usize] {
                    pdf.key(if pdf.jump.is_some() { "enter" } else { "g" });
                }
            })
            .button_label(format!(
                "Page {} of {}. Go to page",
                pdf.page + 1,
                pdf.pages
            ))
            .hint("Type a page number and press Enter", p);
        let fit = if pdf.fit_width {
            "Fit page"
        } else {
            "Fit width"
        };
        let tools = row()
            .gap(px(6.))
            .justify_center()
            .flex_none()
            .child(step(
                Icon::Back,
                "pdf-back",
                "up",
                "Previous page",
                pdf.page > 0,
            ))
            .child(number)
            .child(detail(format!("of {}", pdf.pages), p.ink_2))
            .child(step(
                Icon::Forward,
                "pdf-forward",
                "down",
                "Next page",
                pdf.page + 1 < pdf.pages,
            ))
            .child(div().w(px(1.)).h(px(15.)).bg(p.line))
            .child(
                button(fit, p)
                    .tap(("pdf-fit", side as usize), cx, move |d: &mut Self| {
                        d.focus_pdf(side);
                        if let Preview::Pdf(pdf) = &mut d.app.preview[side as usize] {
                            pdf.fit_width = !pdf.fit_width;
                        }
                    })
                    .button_label(fit),
            );
        col().gap(px(8.)).child(area).child(tools)
    }
}
