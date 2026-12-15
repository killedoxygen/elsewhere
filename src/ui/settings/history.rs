//! Both history actions discard saved state. Keep confirmation on that row
//! and default to cancel, including when a key is held down.
use super::*;

pub(super) const REMEMBER: &str = "Remember recent places";
pub(super) const CLEAR: &str = "Clear history";

#[derive(Clone, Copy)]
pub(super) struct Clear {
    disable: bool,
    proceed: bool,
}

impl Clear {
    pub fn row(self) -> &'static str {
        if self.disable { REMEMBER } else { CLEAR }
    }
}

impl Desktop {
    pub(super) fn change_history(&mut self) {
        if self.app.book.private {
            self.apply(Action::TogglePrivacy);
        } else {
            self.confirm_history(true);
        }
    }

    pub(super) fn request_clear(&mut self) {
        self.confirm_history(false);
    }

    fn confirm_history(&mut self, disable: bool) {
        let clear = Clear {
            disable,
            proceed: false,
        };
        if let Some(page) = &mut self.settings {
            page.confirm = Some(clear);
            self.show_setting(clear.row());
        }
    }

    fn answer_history(&mut self, yes: bool) {
        if let Some(clear) = self.settings.as_mut().and_then(|p| p.confirm.take())
            && yes
        {
            self.apply(if clear.disable {
                Action::TogglePrivacy
            } else {
                Action::ClearHistory
            });
        }
    }

    pub(super) fn history_key(&mut self, event: &KeyDownEvent) {
        if event.is_held {
            return;
        }
        let Some(clear) = self.settings.as_mut().and_then(|p| p.confirm.as_mut()) else {
            return;
        };
        match event.keystroke.key.as_str() {
            "tab" => clear.proceed = !clear.proceed,
            "left" => clear.proceed = false,
            "right" => clear.proceed = true,
            "escape" => self.answer_history(false),
            "enter" | "space" => {
                let yes = clear.proceed;
                self.answer_history(yes);
            }
            _ => {}
        }
    }

    pub(super) fn history_confirm(&self, clear: Clear, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let action = if clear.disable {
            "Clear and turn off"
        } else {
            "Clear history"
        };
        let question = if clear.disable {
            "Turn off history?"
        } else {
            "Clear history?"
        };
        let mut actions = row().gap(px(6.)).justify_end();
        for (name, yes) in [("Cancel", false), (action, true)] {
            actions = actions.child(
                kit::secondary(name, p)
                    .when(yes, |s| s.text_color(p.danger))
                    .tap(name, cx, move |d: &mut Self| d.answer_history(yes))
                    .role(Role::Button)
                    .aria_label(name)
                    .when(clear.proceed == yes, |s| {
                        kit::ring(s, p.focus).aria_active_descendant()
                    }),
            );
        }
        col().gap(px(7.)).p(px(ROW_INSET))
            .child(self.sentence(question, "This clears recent places and past transfers, and turns off reopening tabs on launch. Your files stay where they are."))
            .child(actions)
    }
}
