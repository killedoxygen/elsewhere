//! Native sign-in sheets use a short-lived, masked field. They never reuse
//! the address, search, or rename buffers.
use super::*;
use crate::remote::native::{Answer as Reply, Challenge, Question};

impl Desktop {
    pub(in crate::ui) fn sync_login(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(challenge) = self.app.login() else {
            return;
        };
        self.menu = None;
        self.editing = None;
        if !challenge.question.needs_text() {
            self.login_field = None;
            if !self.focus.is_focused(w) {
                self.focus.focus(w, cx);
            }
            return;
        }
        let ticket = challenge.id;
        if self
            .login_field
            .as_ref()
            .is_some_and(|(id, _)| *id == ticket)
        {
            return;
        }
        let hint = match &challenge.question {
            Question::Account {
                access_key: true, ..
            } => "Secret access key",
            Question::Passphrase(_) => "Key passphrase",
            Question::Interactive { .. } => "Response",
            _ => "Password",
        };
        let field = cx.new(|cx| {
            let mut field = Input::new(true, self.palette, cx);
            field.hint = hint;
            field.focus.focus(w, cx);
            field
        });
        self.login_field = Some((ticket, field));
    }

    pub(super) fn send_secret(&mut self, id: u64, cx: &mut Context<Self>) {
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

    fn key_picker(&self, id: u64, primary_action: bool, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let pick = if primary_action {
            primary("Private key…", p)
        } else {
            button("Private key…", p).bg(p.pill)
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
                            _ if this.app.login().is_some_and(|q| q.id == id) => {
                                this.app.answer_login(id, None);
                                this.app.notice("Couldn’t open the system file picker. Check your desktop settings.");
                            }
                            _ => {}
                        }
                        cx.notify()
                    });
                })
                .detach()
            }))
    }

    pub(in crate::ui) fn sign_in(&self, challenge: &Challenge, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let id = challenge.id;
        let mut content = col().gap(px(10.));
        let mut buttons =
            row()
                .justify_end()
                .flex_none()
                .gap(px(6.))
                .child(
                    button("Cancel", p)
                        .tap("cancel-login", cx, move |d| d.app.answer_login(id, None)),
                );
        let mut alternatives = None;
        let title = match &challenge.question {
            Question::Insecure => {
                content=content.child(div().text_color(p.ink_2).child("This server uses an unencrypted connection. Anyone on the network could read your password and files. Only continue on a trusted network."));
                buttons = buttons.child(primary("Continue unencrypted", p).tap(
                    "allow-unencrypted",
                    cx,
                    move |d| d.app.answer_login(id, Some(Reply::AllowInsecure)),
                ));
                "Unencrypted connection"
            }
            Question::Account { access_key, .. } => {
                if *access_key {
                    "Connect to bucket"
                } else {
                    "Sign in"
                }
            }
            Question::Verify {
                algorithm,
                fingerprint,
            } => {
                let copy = fingerprint.clone();
                let key = col()
                    .rounded(px(7.))
                    .bg(p.surface)
                    .p(px(10.))
                    .gap(px(4.))
                    .child(
                        row()
                            .justify_between()
                            .child(caption(algorithm.clone(), p))
                            .child(
                                button("Copy", p)
                                    .id("copy-fingerprint")
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy.clone(),
                                        ))
                                    })),
                            ),
                    )
                    .child(div().text_size(px(12.)).child(fingerprint.clone()));
                let guidance = "Compare this fingerprint with the one from your server administrator. Elsewhere will remember it for this host and port.";
                content = content
                    .child(div().text_color(p.ink_2).child(guidance))
                    .child(key);
                buttons = buttons.child(primary("Trust and connect", p).tap(
                    "trust-key",
                    cx,
                    move |d| d.app.answer_login(id, Some(Reply::Trust)),
                ));
                "Verify server identity"
            }
            Question::Login {
                password,
                key,
                interactive,
                second_factor,
            } => {
                let mut methods = row().gap(px(6.)).flex_wrap();
                if *key {
                    methods = methods.child(self.key_picker(id, !password, cx));
                    if cfg!(windows) || std::env::var_os("SSH_AUTH_SOCK").is_some() {
                        methods = methods.child(button("SSH agent", p).bg(p.pill).tap(
                            "agent",
                            cx,
                            move |d| d.app.answer_login(id, Some(Reply::Agent)),
                        ));
                    }
                }
                if *interactive {
                    methods = methods.child(button("Keyboard-interactive", p).bg(p.pill).tap(
                        "interactive",
                        cx,
                        move |d| d.app.answer_login(id, Some(Reply::Interactive)),
                    ));
                }
                if *key || *interactive {
                    alternatives = Some(methods);
                }
                if *second_factor {
                    "Continue signing in"
                } else {
                    "Sign in"
                }
            }
            Question::Passphrase(name) => {
                content = content.child(label(name.clone())).child(detail(
                    "This passphrase unlocks your key on this device.",
                    p.ink_2,
                ));
                "Unlock private key"
            }
            Question::Interactive {
                instruction,
                label: question,
            } => {
                if !instruction.is_empty() {
                    content = content.child(div().text_color(p.ink_2).child(instruction.clone()));
                }
                content = content.child(div().child(question.clone()));
                "Question from the server"
            }
            Question::Identity(keys) => {
                for (i, key) in keys.iter().enumerate() {
                    content = content.child(
                        div()
                            .flex_none()
                            .p(px(8.))
                            .rounded(px(6.))
                            .text_size(px(12.))
                            .bg(p.surface)
                            .hover(move |s| s.bg(p.pill))
                            .child(key.clone())
                            .tap(("identity", i), cx, move |d| {
                                d.app.answer_login(id, Some(Reply::Identity(i)))
                            }),
                    );
                }
                "Choose an agent key"
            }
        };
        if let Some((_, editor)) = &self.login_field {
            content = content.child(field(p).child(editor.clone()));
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
                content = content.child(
                    row()
                        .gap(px(6.))
                        .flex_wrap()
                        .child(
                            row()
                                .gap(px(6.))
                                .child(tick(checked, false, p))
                                .child(detail("Save in keychain", p.ink_2))
                                .tap("remember-login", cx, move |d| {
                                    d.remember_login = (!checked).then_some(id)
                                }),
                        )
                        .child(div().flex_1())
                        .child(button("Use saved", p).tap("keychain", cx, move |d| {
                            d.app.answer_login(id, Some(Reply::Saved))
                        })),
                );
            }
            buttons = buttons.child(
                primary("Continue", p)
                    .id("submit-login")
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send_secret(id, cx);
                        cx.notify()
                    })),
            );
        }
        if let Some(methods) = alternatives {
            content = content.child(methods);
        }
        let sheet = surface(p)
            .w(px((self.layout.width - 32.).min(456.)))
            .p(px(16.))
            .gap(px(14.))
            .child(
                col()
                    .gap(px(4.))
                    .child(
                        label(title)
                            .font_weight(STRONG)
                            .text_size(px(15.))
                            .line_height(px(22.)),
                    )
                    .child(div().text_color(p.ink_2).child(challenge.endpoint.clone())),
            )
            .child(
                div()
                    .max_h(px(self.layout.height - 216.))
                    .id(("login", id))
                    .overflow_y_scroll()
                    .child(content),
            )
            .child(buttons);
        div()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_center()
            .occlude()
            .bg(rgba(if self.dark { 0x00000066 } else { 0x25151738 }))
            .child(sheet)
    }
}
