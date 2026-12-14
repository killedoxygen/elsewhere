//! Temporary messages. Sleep for the entire reading interval, then request
//! only the frames that actually draw the exit.
use super::*;
use kit::motion::settle;
use std::time::Instant;

const OFFER: Duration = Duration::from_secs(8);
const MESSAGE: Duration = Duration::from_secs(6);
const ENTER: Duration = Duration::from_millis(170);
const EXIT: Duration = Duration::from_millis(130);

fn visibility(age: Duration, left: Duration, reduced: bool) -> (f32, Option<Duration>) {
    if reduced {
        (1., Some(left))
    } else if age < ENTER {
        (settle(age.as_secs_f32() / ENTER.as_secs_f32()), None)
    } else if left > EXIT {
        (1., Some(left - EXIT))
    } else {
        (settle(left.as_secs_f32() / EXIT.as_secs_f32()), None)
    }
}

impl Desktop {
    pub(super) fn notice(&mut self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let now = Instant::now();
        let trash = self
            .binned
            .filter(|at| now.duration_since(*at) < OFFER && !self.app.binned.is_empty());
        self.binned = trash;
        let (start, duration, body) = if let Some(at) = trash {
            (at, OFFER, self.trash_offer(cx).into_any_element())
        } else {
            let (message, at) = self.app.notice.as_ref()?;
            if now.duration_since(*at) >= MESSAGE {
                self.app.notice = None;
                return None;
            }
            let body = surface(self.palette)
                .max_w(px((self.layout.width - 32.).min(520.)))
                .px(px(14.))
                .py(px(9.))
                .text_size(px(12.))
                .child(message.clone())
                .tap("dismiss-notice", cx, |this: &mut Self| {
                    this.app.notice = None
                });
            (*at, MESSAGE, body.into_any_element())
        };
        let age = now.duration_since(start);
        let (alpha, sleep) = visibility(age, duration - age, cx.reduce_motion());
        match sleep {
            Some(left) => self.wake.within(left, cx),
            None => w.request_animation_frame(),
        }
        Some(
            row()
                .absolute()
                .bottom(px(18. - (7. * (1. - alpha)).round()))
                .opacity(alpha)
                .left_0()
                .right_0()
                .justify_center()
                .child(body),
        )
    }

    fn trash_offer(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let count = self.app.binned.len();
        let words = match count {
            1 => "1 item moved to Trash".to_owned(),
            n => format!("{n} items moved to Trash"),
        };
        let mut toast = surface(p)
            .flex_row()
            .items_center()
            .h(px(38.))
            .pl(px(10.))
            .pr(px(6.))
            .gap(px(8.))
            .child(glyph(Icon::Trash, p.ink_2))
            .child(word(words));
        if engine::files::CAN_RESTORE {
            toast = toast.child(button("Undo", p).bg(p.pill).font_weight(STRONG).tap(
                "undo-trash",
                cx,
                |d: &mut Self| {
                    d.binned = None;
                    d.app.restore()
                },
            ));
        }
        toast.child(
            control(Icon::Close, p)
                .size(px(24.))
                .tap("close-trash", cx, |d: &mut Self| d.binned = None),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, EXIT, MESSAGE, visibility};

    #[test]
    fn notice_sleeps_until_exit_and_reduced_motion_only_wakes_at_expiry() {
        let hold = Duration::from_secs(1);
        assert_eq!(visibility(hold, hold, false), (1., Some(hold - EXIT)));
        assert_eq!(
            visibility(Duration::ZERO, MESSAGE, true),
            (1., Some(MESSAGE))
        );
        assert_eq!(visibility(Duration::ZERO, MESSAGE, false), (0., None));
        assert_eq!(visibility(MESSAGE, Duration::ZERO, false), (0., None));
    }
}
