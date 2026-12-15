use super::*;

fn prompt(title: &'static str, note: impl IntoElement, actions: Div, compact: bool) -> Div {
    col()
        .w_full()
        .items_center()
        .pt(px(if compact { 2. } else { 14. }))
        .child(
            div()
                .text_size(px(if compact { 16. } else { 20. }))
                .line_height(px(26.))
                .text_center()
                .font_weight(STRONG)
                .child(title)
                .id("key-prompt")
                .role(Role::Heading)
                .aria_label(title)
                .aria_level(2),
        )
        .child(row().justify_center().text_center().h(px(38.)).child(note))
        .child(actions.mt(px(if compact { 6. } else { 14. })))
}

impl Desktop {
    pub(super) fn recording(
        &self,
        b: &Browser,
        candidate: Option<&str>,
        cx: &Context<Self>,
    ) -> Div {
        let bindings = &self.app.preferences.shortcuts;
        let cmd = b.selected();
        let p = self.palette;
        let current = bindings.keys(cmd);
        let mut actions = row().gap(px(8.));
        if current != cmd.default_keys() {
            actions = actions.child(
                button("Restore default", p)
                    .tap("reset-key", cx, move |d| {
                        d.save_shortcut(cmd.default_keys())
                    })
                    .role(Role::Button)
                    .aria_label("Restore default"),
            );
        }
        let mut note = row().gap(px(8.)).text_size(px(13.)).text_color(p.ink_2);
        let mut save = None;
        note = match candidate {
            None => note.child("Press a shortcut or click the keys"),
            Some(keys) if matches!(keys.split_whitespace().last(), Some("Ctrl" | "Alt" | "⇧")) => {
                note.child("Choose another key")
            }
            Some(keys) => match bindings.check(cmd, keys) {
                Err(message) => note.child(div().child(message)),
                Ok(()) => {
                    save = Some(keys.to_owned());
                    note.child(keycaps(keys, false, p))
                }
            },
        };
        actions = actions.child(
            primary("Save shortcut", p)
                .when(save.is_none(), |s| s.opacity(0.35))
                .tap("save-keys", cx, move |d| {
                    if let Some(keys) = &save {
                        d.save_shortcut(keys)
                    }
                })
                .role(Role::Button)
                .aria_label("Save shortcut"),
        );
        prompt(cmd.title(), note, actions, self.layout.height < 590.)
    }

    pub(super) fn practice_prompt(&self, b: &Browser, r: &Drill, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let compact = self.layout.height < 590.;
        let mut actions = row().gap(px(8.));
        let Some(cmd) = r.correct.or(r.target()) else {
            if !r.missed.is_empty() {
                actions = actions.child(
                    secondary("Retry missed", p)
                        .tap("retry-missed", cx, |d| {
                            if let Mode::Practice(r) = &mut d.browser().mode {
                                *r = Drill::new(&r.missed);
                            }
                        })
                        .role(Role::Button)
                        .aria_label("Practice missed shortcuts"),
                );
            }
            actions = actions.child(
                secondary("Practice again", p)
                    .tap("again", cx, |d| d.browser().practice())
                    .role(Role::Button)
                    .aria_label("Practice again"),
            );
            return prompt(
                "Round complete",
                detail(
                    format!("{} of {} without a hint", r.total - r.missed.len(), r.total),
                    p.ink_2,
                ),
                actions,
                compact,
            );
        };
        let progress = r.total - r.remaining.len() + usize::from(r.correct.is_none());
        let keys = self.app.preferences.shortcuts.keys(cmd);
        let mut note = row().gap(px(8.)).text_size(px(13.)).text_color(p.ink_2);
        note = if r.correct.is_some() {
            note.child(glyph(Icon::Check, p.ink)).child("Correct")
        } else if r.hint {
            note.child(if r.wrong { "Try again with" } else { "Press" })
                .child(keycaps(keys, false, p))
        } else {
            note.child("Press the shortcut")
        };
        actions = actions
            .child(
                button("Skip", p)
                    .tap("skip", cx, |d| {
                        if let Mode::Practice(r) = &mut d.browser().mode
                            && r.correct.is_none()
                        {
                            r.skip();
                        }
                    })
                    .role(Role::Button)
                    .aria_label("Skip this shortcut"),
            )
            .child(
                secondary("Hint", p)
                    .gap(px(6.))
                    .child(kit::cap("?", p))
                    .tap("hint", cx, |d| {
                        if let Mode::Practice(r) = &mut d.browser().mode
                            && r.correct.is_none()
                        {
                            r.reveal();
                        }
                    })
                    .role(Role::Button)
                    .aria_label("Show keys"),
            );
        col()
            .w_full()
            .items_center()
            .child(detail(
                format!("{}   {progress} of {}", GROUPS[b.group].title, r.total),
                p.ink_2,
            ))
            .child(prompt(cmd.title(), note, actions, compact))
    }
}
