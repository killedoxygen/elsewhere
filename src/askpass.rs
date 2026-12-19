//! OpenSSH invokes this window in a separate process. Only an explicit
//! acceptance writes a reply to the pipe. Closing the window cancels it.
use gpui::{prelude::*, *};
use kit::{window, *};
use std::io::Write;

struct Prompt {
    question: String,
    confirm: bool,
    input: Entity<Input>,
    focus: FocusHandle,
}
impl Prompt {
    fn accept(&self, cx: &App) -> ! {
        let answer = if self.confirm {
            "yes"
        } else {
            self.input.read(cx).value.as_str()
        };
        let mut out = std::io::stdout().lock();
        let written = writeln!(out, "{answer}").and_then(|_| out.flush());
        std::process::exit(if written.is_ok() { 0 } else { 1 })
    }
}
impl Render for Prompt {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::of(window::system_dark(w));
        if self.input.read(cx).palette.ink != p.ink {
            self.input.update(cx, |input, cx| {
                input.palette = p;
                cx.notify();
            });
        }
        base(p)
            .track_focus(&self.focus)
            .p(px(16.))
            .gap(px(8.))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.prefer_character_input || this.input.read(cx).composing() {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "escape" => std::process::exit(1),
                    "enter" if !this.confirm => this.accept(cx),
                    _ => {}
                }
            }))
            .child(
                label(if self.confirm {
                    "Confirm SSH connection"
                } else {
                    "SSH authentication"
                })
                .font_weight(STRONG)
                .text_size(px(15.)),
            )
            .child(
                div()
                    .id("question")
                    .flex_1()
                    .overflow_y_scroll()
                    .child(self.question.clone()),
            )
            .when(!self.confirm, |s| {
                s.child(ring(field(p), p.focus).child(self.input.clone()))
            })
            .child(
                row()
                    .justify_end()
                    .gap(px(6.))
                    .child(
                        button("Cancel", p)
                            .id("cancel")
                            .cursor_pointer()
                            .on_click(|_, _, _| std::process::exit(1)),
                    )
                    .child(
                        primary(if self.confirm { "Confirm" } else { "Continue" }, p)
                            .id("accept")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| this.accept(cx))),
                    ),
            )
    }
}
pub fn run() -> ! {
    let question = std::env::args_os()
        .nth(1)
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let confirm = std::env::var("SSH_ASKPASS_PROMPT").is_ok_and(|s| s == "confirm")
        || question.contains("(yes/no");
    let rows = question
        .lines()
        .map(|line| line.chars().count().div_ceil(54).max(1))
        .sum::<usize>();
    let height = (if confirm { 128. } else { 170. }) + 18. * rows.clamp(1, 9) as f32;
    window::launch(
        "OpenSSH for Elsewhere",
        "elsewhere",
        window::Frame::System,
        [510., height],
        [400., if confirm { 146. } else { 188. }],
        move |w, cx| {
            match crate::model::Preferences::load() {
                Ok(settings) => cx.set_reduce_motion(settings.reduce_motion),
                Err(error) => eprintln!("Couldn’t load preferences. {error:#}"),
            }
            let focus = cx.focus_handle();
            let input = cx.new(|cx| Input::new(true, Palette::of(window::system_dark(w)), cx));
            if confirm {
                focus.focus(w, cx)
            } else {
                input.read(cx).focus.clone().focus(w, cx)
            }
            Prompt {
                question,
                confirm,
                input,
                focus,
            }
        },
    );
    std::process::exit(1)
}
