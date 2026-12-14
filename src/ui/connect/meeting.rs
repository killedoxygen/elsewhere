//! Before a host lets a tab in it may ask something: whether its key is the right one,
//! a password, which key to use. The question is asked where its files will be, with what
//! has already happened above it and what comes after below.
use super::*;
use engine::remote::native::{Answer as Reply, Challenge, Question};
use kit::{cap, field};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum Choice {
    Proceed,
    Cancel,
}

/// The steps of reaching a host, and which one a question belongs to.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    Key,
    SignIn,
}

fn step_of(question: &Question) -> Step {
    match question {
        Question::Verify { .. } | Question::Insecure => Step::Key,
        _ => Step::SignIn,
    }
}

impl Desktop {
    /// The question on show: the one for the folder in front of the side in use, or else
    /// one for the other side, or else one that belongs to no tab.
    pub(in crate::ui) fn shown_login(&self) -> Option<u64> {
        let active = self.app.folders.active;
        [active, active.opposite()]
            .into_iter()
            .filter(|&side| self.visible(side))
            .find_map(|side| self.app.login(self.app.folders.front(side).id))
            .or_else(|| self.app.stray_login())
            .map(|challenge| challenge.id)
    }

    fn challenge(&self, ticket: u64) -> Option<&Challenge> {
        [Side::Left, Side::Right]
            .into_iter()
            .filter_map(|side| self.app.login(self.app.folders.front(side).id))
            .find(|challenge| challenge.id == ticket)
            .or_else(|| self.app.stray_login().filter(|c| c.id == ticket))
    }

    /// There is no default answer. Focus belongs to this particular question,
    /// so advancing to a second host cannot inherit approval from the first.
    pub(in crate::ui) fn choose_login(&mut self, id: u64, key: &str, reverse: bool) {
        use Choice::*;
        let Some(challenge) = self.challenge(id) else {
            return;
        };
        let proceed = match challenge.question {
            Question::Verify { .. } => Reply::Trust,
            Question::Insecure => Reply::AllowInsecure,
            _ => return,
        };
        let choice = self.login_choice.filter(|(ticket, _)| *ticket == id);
        match (key, choice) {
            ("tab", current) => {
                let next = match current {
                    Some((_, Proceed)) => Cancel,
                    None if reverse => Cancel,
                    _ => Proceed,
                };
                self.login_choice = Some((id, next));
            }
            ("space", Some((_, action))) => {
                self.login_choice = None;
                self.app
                    .answer_login(id, (action == Proceed).then_some(proceed));
            }
            _ => {}
        }
    }

    /// Give a question that needs typing its own short-lived, masked field. It never
    /// shares a buffer with the address, a filter or a name.
    pub(in crate::ui) fn sync_login(
        &mut self,
        ticket: u64,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(challenge) = self.challenge(ticket) else {
            return;
        };
        let (typed, hint) = (
            challenge.question.needs_text(),
            match &challenge.question {
                Question::Account {
                    access_key: true, ..
                } => "Secret access key",
                Question::Passphrase(_) => "Key passphrase",
                Question::Interactive { .. } => "Response",
                _ => "Password",
            },
        );
        self.login_choice = self.login_choice.filter(|(id, _)| *id == ticket);
        self.menu = None;
        self.editing = None;
        if !typed {
            self.login_field = None;
            if !self.focus.is_focused(w) {
                self.focus.focus(w, cx);
            }
            return;
        }
        if self
            .login_field
            .as_ref()
            .is_some_and(|(id, _)| *id == ticket)
        {
            return;
        }
        let field = cx.new(|cx| {
            let mut field = Input::new(true, self.palette, cx);
            field.hint = hint;
            field.focus.focus(w, cx);
            field
        });
        self.login_field = Some((ticket, field));
    }

    pub(in crate::ui) fn send_secret(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some((ticket, field)) = &self.login_field else {
            return;
        };
        if *ticket != id {
            return;
        }
        let value = field.update(cx, |input, _| input.take_secret());
        self.login_field = None;
        let answer = if self.remember_login.take() == Some(id) {
            Reply::Remember(value)
        } else {
            Reply::Secret(value)
        };
        self.app.answer_login(id, Some(answer));
    }

    fn key_picker(&self, id: u64, lead: bool, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let pick = if lead {
            primary("Choose a key file…", p)
        } else {
            button("Choose a key file…", p)
                .bg(p.pill)
                .font_weight(STRONG)
        };
        pick.id("pick-key")
            .cursor_pointer()
            .on_click(cx.listener(move |_, _, _, cx| {
                let selection = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some("Use private key".into()),
                });
                cx.spawn(async move |this, cx| {
                    let result = selection.await;
                    let _ = this.update(cx, |this, cx| {
                        match result {
                            Ok(Ok(Some(mut files))) => {
                                if let Some(file) = files.pop() {
                                    this.app.answer_login(id, Some(Reply::Key(file)))
                                }
                            }
                            Ok(Ok(None)) => {}
                            _ if this.shown_login() == Some(id) => {
                                this.app.answer_login(id, None);
                                this.app.notice(
                                    "Couldn’t open the system file picker. Check your desktop settings.",
                                );
                            }
                            _ => {}
                        }
                        cx.notify()
                    });
                })
                .detach()
            }))
    }

    /// One line of what happens on the way in: done, happening now, or still to come.
    fn step(&self, text: String, at: std::cmp::Ordering) -> Div {
        let p = self.palette;
        use std::cmp::Ordering::*;
        let mark = match at {
            Less => glyph(Icon::Check, p.ink_3).into_any_element(),
            Equal => glyph(Icon::ArrowRight, p.accent).into_any_element(),
            Greater => div().size(px(24.)).flex_none().into_any_element(),
        };
        row().h(px(28.)).gap(px(6.)).child(mark).child(match at {
            Less => label(text).text_color(p.ink_2),
            Equal => label(text).font_weight(STRONG),
            Greater => label(text).text_color(p.ink_3),
        })
    }

    /// The fingerprint in groups of four, so it can be read out and compared by eye.
    fn fingerprint(&self, fingerprint: &str, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let body = fingerprint.split_once(':').map_or(fingerprint, |(_, b)| b);
        let mut groups = row().flex_wrap().gap_x(px(11.)).gap_y(px(2.));
        let chars: Vec<char> = body.chars().collect();
        for chunk in chars.chunks(4) {
            groups = groups.child(word(chunk.iter().collect::<String>()).font_weight(STRONG));
        }
        let copy = fingerprint.to_owned();
        row()
            .rounded(px(8.))
            .bg(p.raised)
            .px(px(14.))
            .py(px(11.))
            .gap(px(10.))
            .items_start()
            .text_size(px(14.))
            .child(groups.flex_1())
            .child(
                control(Icon::Copy, p)
                    .size(px(24.))
                    .id("copy-fingerprint")
                    .cursor_pointer()
                    .on_click(cx.listener(move |d, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                        d.app.notice("Key copied.");
                        cx.notify()
                    }))
                    .tooltip(hint("Copy the whole key", p)),
            )
    }

    /// Everything a question needs below its heading: what it is about, the field if it
    /// wants one, and its buttons with the one to press last.
    fn question(&self, challenge: &Challenge, cx: &Context<Self>) -> (String, String, Div) {
        let p = self.palette;
        let id = challenge.id;
        let place = challenge.endpoint.clone();
        let name = place
            .rsplit('@')
            .next()
            .unwrap_or(&place)
            .split(':')
            .next()
            .unwrap_or(&place)
            .to_owned();
        let mut body = col().gap(px(10.));
        // The one to press comes first, then the other ways in, then the way out.
        let mut lead: Option<Stateful<Div>> = None;
        let mut buttons = row().flex_none().gap(px(6.)).flex_wrap();
        let focus = |button: Stateful<Div>, choice: Choice| {
            button
                .role(Role::Button)
                .when(self.login_choice == Some((id, choice)), |b| {
                    b.border_2().border_color(p.accent).aria_active_descendant()
                })
        };
        let stop = focus(
            button("Not now", p)
                .bg(p.pill)
                .font_weight(STRONG)
                .gap(px(8.))
                .child(cap("Esc", p))
                .tap("cancel-login", cx, move |d: &mut Self| {
                    d.app.answer_login(id, None)
                }),
            Choice::Cancel,
        );
        let go = |title: &'static str| {
            primary(title, p).gap(px(8.)).child(
                cap("↵", p)
                    .bg(kit::mix(p.ink, p.surface, 0.2))
                    .text_color(p.surface),
            )
        };
        let (say, qualify) = match &challenge.question {
            Question::Insecure => {
                body = body.child(self.sentence(
                    "",
                    "Anyone on the network between here and there could read your password and your files. Go on only if you trust that network.",
                ));
                buttons = buttons.child(focus(
                    primary("Go on unencrypted", p).tap(
                        "allow-unencrypted",
                        cx,
                        move |d: &mut Self| d.app.answer_login(id, Some(Reply::AllowInsecure)),
                    ),
                    Choice::Proceed,
                ));
                (
                    format!("{name} does not encrypt."),
                    "Nothing sent to it is private.".to_owned(),
                )
            }
            Question::Verify {
                algorithm,
                fingerprint,
            } => {
                body = body
                    .child(
                        row()
                            .gap(px(8.))
                            .child(caption("Its key", p).text_color(p.ink_2))
                            .child(caption(algorithm.clone(), p)),
                    )
                    .child(self.fingerprint(fingerprint, cx))
                    .child(self.sentence(
                        "",
                        format!(
                            "If this matches what the owner of {name} gave you, trust it and you will not be asked again. If it does not, stop here."
                        ),
                    ));
                buttons = buttons.child(focus(
                    primary("Trust and connect", p).tap("trust-key", cx, move |d: &mut Self| {
                        d.app.answer_login(id, Some(Reply::Trust))
                    }),
                    Choice::Proceed,
                ));
                (
                    format!("Meeting {name} for the first time."),
                    "Check its key before you go on.".to_owned(),
                )
            }
            Question::Account { access_key, .. } => (
                format!("Signing in to {name}."),
                if *access_key {
                    "It wants the secret access key."
                } else {
                    "It wants a password."
                }
                .to_owned(),
            ),
            Question::Login {
                password,
                key,
                interactive,
                second_factor,
            } => {
                if *key {
                    buttons = buttons.child(self.key_picker(id, !password, cx));
                    if cfg!(windows) || std::env::var_os("SSH_AUTH_SOCK").is_some() {
                        buttons = buttons.child(
                            button("Use the SSH agent", p)
                                .bg(p.pill)
                                .font_weight(STRONG)
                                .tap("agent", cx, move |d: &mut Self| {
                                    d.app.answer_login(id, Some(Reply::Agent))
                                }),
                        );
                    }
                }
                if *interactive {
                    buttons = buttons.child(
                        button("Answer its questions", p)
                            .bg(p.pill)
                            .font_weight(STRONG)
                            .tap("interactive", cx, move |d: &mut Self| {
                                d.app.answer_login(id, Some(Reply::Interactive))
                            }),
                    );
                }
                (
                    format!("Signing in to {name}."),
                    if *second_factor {
                        "It wants one more thing."
                    } else if *password && *key {
                        "It takes a password or a key."
                    } else if *password {
                        "It wants a password."
                    } else {
                        "It wants a key."
                    }
                    .to_owned(),
                )
            }
            Question::Passphrase(key) => {
                body = body.child(self.sentence(
                    "",
                    format!("{key} is locked with a passphrase. It stays on this computer."),
                ));
                (
                    format!("Signing in to {name}."),
                    "Your key needs unlocking.".to_owned(),
                )
            }
            Question::Interactive {
                instruction,
                label: asked,
            } => {
                if !instruction.is_empty() {
                    body = body.child(self.sentence("", instruction.clone()));
                }
                body = body.child(div().child(asked.clone()));
                (
                    format!("Signing in to {name}."),
                    "It is asking something.".to_owned(),
                )
            }
            Question::Identity(keys) => {
                for (i, key) in keys.iter().enumerate() {
                    body = body.child(
                        row()
                            .flex_none()
                            .min_h(px(metric::ROW))
                            .px(px(8.))
                            .rounded(px(6.))
                            .text_size(px(12.))
                            .hover(move |s| s.bg(p.hover))
                            .child(label(key.clone()))
                            .tap(("identity", i), cx, move |d: &mut Self| {
                                d.app.answer_login(id, Some(Reply::Identity(i)))
                            }),
                    );
                }
                (
                    format!("Signing in to {name}."),
                    "Your agent holds several keys. Pick the one it knows.".to_owned(),
                )
            }
        };
        if let Some((_, editor)) = &self.login_field {
            body = body.child(
                field(p)
                    .h(px(40.))
                    .bg(p.raised)
                    .border_color(p.accent)
                    .child(editor.clone()),
            );
            if matches!(
                challenge.question,
                Question::Login {
                    password: true,
                    second_factor: false,
                    ..
                } | Question::Account {
                    cleartext: false,
                    ..
                }
            ) {
                let checked = self.remember_login == Some(id);
                body = body.child(
                    row()
                        .gap(px(8.))
                        .child(
                            row()
                                .gap(px(8.))
                                .child(tick(checked, false, p))
                                .child(label("Keep it in the keychain"))
                                .tap("remember-login", cx, move |d: &mut Self| {
                                    d.remember_login = (!checked).then_some(id)
                                }),
                        )
                        .child(div().flex_1())
                        .child(button("Use the one kept", p).tap(
                            "keychain",
                            cx,
                            move |d: &mut Self| d.app.answer_login(id, Some(Reply::Saved)),
                        )),
                );
            }
            lead = Some(
                go("Sign in")
                    .id("submit-login")
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send_secret(id, cx);
                        cx.notify()
                    })),
            );
        }
        let buttons = row()
            .flex_none()
            .gap(px(6.))
            .flex_wrap()
            .children(lead)
            .child(buttons)
            .child(stop);
        (say, qualify, body.child(buttons))
    }

    /// A host asking before it lets a tab in, drawn where the tab's files will be.
    pub(in crate::ui) fn meeting(
        &self,
        tab: TabId,
        challenge: &Challenge,
        cx: &Context<Self>,
    ) -> Div {
        let side = self.app.folders.side_of(tab).unwrap_or(Side::Right);
        let width = self.layout.pane(side);
        let margin = if width < 440. { 16. } else { 34. };
        let (say, qualify, body) = self.question(challenge, cx);
        let at = step_of(&challenge.question);
        let place = &challenge.endpoint;
        let service = engine::address::service::Address::parse(place).ok();
        let (login, address) = match &service {
            Some(s) => (s.user.as_str(), s.hostname.as_str()),
            None => place.rsplit_once('@').unwrap_or(("", place.as_str())),
        };
        let steps = [
            (None, format!("Reached {address}")),
            (
                Some(Step::Key),
                match (&challenge.question, at) {
                    (Question::Verify { .. }, _) => "It is new to this computer".to_owned(),
                    (Question::Insecure, _) => "It does not encrypt".to_owned(),
                    _ => match &service {
                        None => "Its key is the one this computer knows".to_owned(),
                        Some(s) if s.cleartext => {
                            format!("{} without encryption", s.protocol.label())
                        }
                        Some(s) => format!("{} over TLS", s.protocol.label()),
                    },
                },
            ),
            (
                Some(Step::SignIn),
                if login.is_empty() {
                    "Sign in".to_owned()
                } else if at == Step::SignIn {
                    format!("Sign in as {login}")
                } else {
                    format!("Then sign in as {login}")
                },
            ),
        ];
        let mut list = col();
        for (step, text) in steps {
            let order = match step {
                None => std::cmp::Ordering::Less,
                Some(step) => step.cmp(&at),
            };
            list = list.child(self.step(text, order));
        }
        col().size_full().relative().child(
            col()
                .id(("meeting", challenge.id))
                .w(px((width - margin * 2.).min(562.)))
                .ml(px(margin))
                .mt(px(if self.layout.height >= 520. { 52. } else { 22. }))
                .pb(px(16.))
                .gap(px(14.))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(
                    self.sentence(say, qualify)
                        .text_size(px(if width < 400. { 18. } else { 22. }))
                        .line_height(px(28.)),
                )
                .child(list)
                .child(Reveal::Inline.show(("login-step", challenge.id), body.pl(px(30.)))),
        )
    }

    /// A question that belongs to no tab: a host being reached again for a transfer.
    pub(in crate::ui) fn stray_sign_in(&self, challenge: &Challenge, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let (say, qualify, body) = self.question(challenge, cx);
        let sheet = surface(p)
            .w(px((self.layout.width - 32.).min(456.)))
            .max_h(px(self.layout.height - 36.))
            .p(px(16.))
            .gap(px(12.))
            .child(self.sentence(say, qualify))
            .child(
                div()
                    .id(("login", challenge.id))
                    .overflow_y_scroll()
                    .child(body),
            );
        self.modal(sheet)
    }
}
