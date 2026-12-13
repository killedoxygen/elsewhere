//! Both first launch and the host switcher use the same address field.
use super::*;

impl Desktop {
    fn connect_dimensions(&self) -> (f32, f32) {
        let l = self.layout;
        let width = l.pane(Side::Remote);
        let margin = if width < 440. { 16. } else { 36. };
        let top = if self.app.view.preferences.welcomed {
            34.
        } else {
            (l.height - 454.) * 0.34
        };
        (
            (width - margin * 2.).min(432.),
            top.clamp(12., (l.height - 435.).clamp(12., 146.)),
        )
    }

    pub(in crate::ui::views) fn protocol_anchor(&self) -> Point<Pixels> {
        if matches!(self.app.view.dialog, Some(Dialog::Connect)) {
            let (width, height) = self.switcher_size();
            return point(
                px((self.layout.width + width) / 2. - 68.),
                px((self.layout.height - height) / 2. + 8.),
            );
        }
        let (width, top) = self.connect_dimensions();
        let l = self.layout;
        point(
            px(l.width - l.gutter - (l.pane(Side::Remote) - width) / 2. - 20.),
            px(l.gutter + 39. + top + 32. + if l.compact { 36. } else { 0. }),
        )
    }

    pub(in crate::ui::views) fn switcher_size(&self) -> (f32, f32) {
        (
            (self.layout.width - 32.).min(502.),
            (self.layout.height - 132.).min(312.),
        )
    }

    pub(in crate::ui::views) fn enter_details(&self, cx: &Context<Self>) -> impl IntoElement {
        let p = self.palette;
        row()
            .gap(px(2.))
            .px(px(4.))
            .h(px(26.))
            .rounded(px(5.))
            .hover(move |s| s.bg(p.hover))
            .child(detail("Enter details", p.ink_2))
            .child(glyph(Icon::ChevronDown, p.ink_3).size(px(17.)))
            .tap("manual", cx, |d| {
                d.open_menu(Menu::Protocols(0), d.protocol_anchor())
            })
            .tooltip(hint("Choose a protocol    Tab", p))
    }

    pub(in crate::ui::views) fn connection_page(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let v = &self.app.view;
        let (width, top) = self.connect_dimensions();
        let compact = width < 355. || self.layout.height < 540.;
        let connecting = self.app.connecting();
        let title = if connecting {
            "Connecting…"
        } else if v.preferences.welcomed {
            "Where to?"
        } else {
            "Open a server"
        };
        let mut content = col().w(px(width)).mt(px(top)).flex_1().pb(px(10.)).child(
            row()
                .flex_none()
                .h(px(36.))
                .justify_between()
                .child(
                    label(title)
                        .font_weight(STRONG)
                        .text_size(px(if compact { 20. } else { 26. }))
                        .line_height(px(32.)),
                )
                .when(!connecting, |r| r.child(self.enter_details(cx))),
        );
        if connecting {
            let waiting = v
                .connect_started
                .is_some_and(|t| t.elapsed() > Duration::from_millis(1500));
            content = content
                .child(
                    row()
                        .h(px(52.))
                        .gap(px(8.))
                        .child(glyph(Icon::Host, p.ink_2))
                        .child(
                            label(self.app.opening.clone().unwrap_or_default())
                                .font_weight(STRONG)
                                .flex_1(),
                        )
                        .child(button("Cancel", p).bg(p.pill).action(
                            "cancel-open",
                            cx,
                            Action::CancelConnect,
                        )),
                )
                .when(waiting && self.app.login().is_none(), |r| {
                    r.child(detail("Waiting for the server…", p.ink_2))
                });
        } else {
            if !v.preferences.welcomed && self.layout.height >= 500. {
                content = content.child(
                    div()
                        .mt(px(4.))
                        .flex_none()
                        .text_color(p.ink_2)
                        .child("Paste an address or enter an SSH alias."),
                );
            }
            content = content
                .child(div().h(px(if compact { 10. } else { 18. })).flex_none())
                .child(self.server_choices(true, &self.candidates(), cx));
        }
        col().size_full().items_center().child(content)
    }

    pub(super) fn pair_preview(&self, selected: Option<&Candidate>) -> Option<Div> {
        let pair = match selected?.source {
            Source::Recent(i) => self.app.book.recent.get(i)?,
            Source::Saved(i) => self.app.book.pairs.get(i)?,
            _ => return None,
        };
        let (local, _) = paths::of_pair(&self.app, pair);
        Some(
            row()
                .gap(px(7.))
                .flex_none()
                .h(px(33.))
                .child(glyph(Icon::Folder, self.palette.ink_3).size(px(20.)))
                .child(detail(
                    format!("Also opens {}", local.path),
                    self.palette.ink_2,
                )),
        )
    }

    pub(in crate::ui::views) fn browse_folder(&mut self, cx: &mut Context<Self>) {
        self.menu = None;
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose folder".into()),
        });
        cx.spawn(async move |this, cx| {
            let selection = selection.await;
            let _ = this.update(cx, |d, cx| {
                match selection {
                    Ok(Ok(Some(mut items))) => {
                        if let Some(path) = items.pop() {
                            d.app
                                .apply(Action::Navigate(Side::Local, Location::Local(path)));
                        }
                    }
                    Ok(Ok(None)) => (),
                    _ => d.ask(Dialog::GoTo(Side::Local), d.app.local.path.label()),
                }
                cx.notify()
            });
        })
        .detach();
    }
}
