//! Temporary messages. Sleep for the entire reading interval, then request
//! only the frames that actually draw the exit.
use super::*;
use kit::motion::settle;
use std::time::Instant;

const MAX_WIDTH: f32 = 520.;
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

/// A dismissed notice belongs to the current decisions. Changing folders,
/// scrolling and editing a filter never change what is waiting for review.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Pending {
    first: Option<u64>,
    conflicts: usize,
    failures: usize,
    edits: usize,
    saved: Option<(u64, engine::transfer::Fingerprint)>,
}

impl Pending {
    fn jobs(self) -> usize {
        self.conflicts + self.failures
    }

    fn message(self, name: &str) -> String {
        match (self.conflicts, self.failures, self.edits) {
            (0, 0, 1) => format!("Saved changes to {name}"),
            (0, 0, n) => format!("{n} edited files ready to upload"),
            (1, 0, 0) => format!("Conflict in {name}"),
            (0, 1, 0) => format!("Transfer failed for {name}"),
            (n, 0, 0) => format!("{n} transfer conflicts"),
            (0, n, 0) => format!("{n} transfers failed"),
            (a, b, c) => format!("{} items need review", a + b + c),
        }
    }
}

impl Desktop {
    // Keep a centered notification clear of the Settings hit target.
    fn notice_width(&self) -> f32 {
        (self.layout.width - 2. * (metric::CONTROL + 16.)).min(MAX_WIDTH)
    }

    pub(super) fn pending_edits(
        &self,
    ) -> impl Iterator<Item = (u64, engine::transfer::Fingerprint)> + '_ {
        self.app
            .edits
            .iter()
            .filter_map(|(&id, session)| session.pending_upload().map(|hash| (id, hash)))
    }

    pub(super) fn transfer_badge(&self) -> usize {
        self.app.jobs.badge() + self.pending_edits().count()
    }

    fn pending(&self) -> Option<Pending> {
        use crate::model::Group;
        let jobs = &self.app.jobs;
        let conflicts = jobs.group(Group::Review);
        let failures = jobs.group(Group::Failed);
        let first = conflicts
            .iter()
            .chain(failures.iter())
            .next()
            .map(|i| jobs[i].task.id);
        let mut edits = self.pending_edits();
        let saved = edits.next();
        if first.is_none() && saved.is_none() {
            return None;
        }
        Some(Pending {
            first,
            conflicts: conflicts.len(),
            failures: failures.len(),
            edits: usize::from(saved.is_some()) + edits.count(),
            saved,
        })
    }

    pub(super) fn pending_menu(&self) -> Option<Menu> {
        let pending = self.pending()?;
        pending
            .first
            .map(Menu::Review)
            .or_else(|| pending.saved.map(|(id, _)| Menu::SavedEdit(id)))
    }

    fn review_notice(&self, pending: Pending, cx: &Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let name = pending
            .first
            .and_then(|id| self.app.jobs.find(id).map(|(_, j)| j.task.to.name()))
            .or_else(|| {
                pending
                    .saved
                    .and_then(|(id, _)| self.app.edits.get(&id).map(|e| e.copy.original.name()))
            })
            .unwrap_or_default();
        let message = pending.message(name);
        let action = primary("Review", p)
            .tap("review-pending", cx, move |d: &mut Self| {
                if d.pending() != Some(pending) {
                    return;
                }
                match (pending.first, pending.jobs(), pending.edits) {
                    (Some(id), 1, 0) => d.details(id),
                    (None, _, _) => d.ask(Dialog::Edits, ""),
                    _ => d.view.transfers = true,
                }
            })
            .button_label("Review pending changes")
            .aria_description(message.clone())
            .hint(self.keys("Review next", Cmd::Review), p);
        let close = control(Icon::Close, p)
            .tap("hide-pending", cx, move |d: &mut Self| {
                d.dismissed_review = Some(pending);
            })
            .button_label("Dismiss notification")
            .hint("Dismiss and keep in Transfers", p);
        let icon = if pending.first.is_some() {
            Icon::Warning
        } else {
            Icon::Transfers
        };
        let body = surface(p, kit::Layer::Popover)
            .id("review-status")
            .role(Role::Status)
            .aria_label(message.clone())
            .flex_row()
            .items_center()
            .gap(px(8.))
            .h(px(42.))
            .pl(px(10.))
            .pr(px(6.))
            .max_w(px(self.notice_width().min(480.)))
            .child(glyph(icon, p.accent).size(px(21.)).flex_none())
            .child(label(message).text_size(px(12.5)).mr(px(4.)))
            .child(action)
            .child(close);
        Reveal::Inline.show("pending-review", body)
    }

    /// One short offer after background preparation. Settings keeps the action
    /// available after it expires or the user dismisses it.
    fn update_notice(&mut self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let crate::model::updates::Update::Ready(version, _) = &self.app.updates.state else {
            self.update_notice_until = None;
            return None;
        };
        let now = Instant::now();
        let until = *self.update_notice_until.get_or_insert(now + OFFER);
        if now >= until {
            return None;
        }
        let left = until - now;
        let p = self.palette;
        let title = format!("Elsewhere {version}");
        let message = if self.app.preferences.auto_update {
            "Installs when you quit"
        } else {
            "Ready to install"
        };
        let body = surface(p, kit::Layer::Popover)
            .id("update-status")
            .role(Role::Status)
            .aria_label(format!("{title} is ready. {message}"))
            .flex_row()
            .items_center()
            .gap(px(8.))
            .h(px(54.))
            .pl(px(14.))
            .pr(px(6.))
            .max_w(px(self.notice_width()))
            .child(
                col()
                    .mr(px(6.))
                    .child(label(title).font_weight(STRONG))
                    .child(detail(message, p.ink_2)),
            )
            .child(
                kit::secondary("Restart now", p)
                    .tap("restart-update", cx, Self::update_and_restart)
                    .button_label("Update and restart"),
            )
            .child(
                control(Icon::Close, p)
                    .tap("hide-update", cx, |d: &mut Self| {
                        d.update_notice_until = Some(Instant::now())
                    })
                    .button_label("Dismiss update notification")
                    .hint("Dismiss and keep in Settings", p),
            );
        Some(self.timed_notice(body, OFFER - left, left, w, cx))
    }

    pub(super) fn notices(&mut self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let pending = self.pending();
        if self.dismissed_review != pending {
            self.dismissed_review = None;
        }
        let status = self.notice(w, cx);
        let unobstructed = self.settings.is_none()
            && !self.view.transfers
            && self.view.dialog.is_none()
            && self.menu.is_none()
            && self.shown_login().is_none();
        let review = pending.filter(|_| self.dismissed_review.is_none() && unobstructed);
        let update = if unobstructed && !self.app.quitting && review.is_none() && status.is_none() {
            self.update_notice(w, cx)
        } else {
            None
        };
        if status.is_none() && review.is_none() && update.is_none() {
            return None;
        }
        // Reserve room for both buttons before hover so the notice stays put
        // while the pointer moves between Settings and Update.
        let corner_width = workspace::CORNER_CLEARANCE + metric::INSET + metric::CONTROL;
        let above_corner = !self.view.shelf
            && self.settings.is_none()
            && self.layout.width < MAX_WIDTH + 2. * corner_width
            && self.update_action().is_some();
        let bottom = if above_corner {
            18. + metric::CONTROL
        } else {
            18.
        };
        Some(
            col()
                .absolute()
                .bottom(px(bottom))
                .left_0()
                .right_0()
                .items_center()
                .gap(px(8.))
                .children(status)
                .children(update)
                .children(review.map(|item| self.review_notice(item, cx))),
        )
    }

    fn notice(&mut self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let now = Instant::now();
        let offer = self
            .app
            .changes
            .offer
            .filter(|(at, _)| now.duration_since(*at) < OFFER);
        self.app.changes.offer = offer;
        let (start, duration, body) = if let Some((at, count)) = offer {
            (at, OFFER, self.trash_offer(count, cx).into_any_element())
        } else {
            let (message, at) = self.app.notice.as_ref()?;
            if now.duration_since(*at) >= MESSAGE {
                self.app.notice = None;
                return None;
            }
            let body = surface(self.palette, kit::Layer::Popover)
                .max_w(px(self.notice_width()))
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
        Some(self.timed_notice(body, age, duration - age, w, cx))
    }

    fn timed_notice(
        &mut self,
        body: impl IntoElement,
        age: Duration,
        left: Duration,
        w: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let (alpha, sleep) = visibility(age, left, cx.reduce_motion());
        match sleep {
            Some(left) => self.wake.within(left, cx),
            None => w.request_animation_frame(),
        }
        row()
            .relative()
            .top(px((7. * (1. - alpha)).round()))
            .opacity(alpha)
            .justify_center()
            .child(body)
    }

    fn trash_offer(&self, count: usize, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let words = match count {
            1 => "1 item moved to Trash".to_owned(),
            n => format!("{n} items moved to Trash"),
        };
        let toast = surface(p, kit::Layer::Popover)
            .flex_row()
            .items_center()
            .max_w(px(self.notice_width()))
            .h(px(38.))
            .pl(px(10.))
            .pr(px(6.))
            .gap(px(8.))
            .child(glyph(Icon::Trash, p.ink_2))
            .child(word(words));
        toast
            .child(
                kit::secondary("Undo", p)
                    .tap("undo-trash", cx, |d: &mut Self| d.app.undo(false))
                    .button_label("Undo Move to Trash"),
            )
            .child(
                control(Icon::Close, p)
                    .size(px(24.))
                    .tap("close-trash", cx, |d: &mut Self| d.app.changes.offer = None)
                    .button_label("Dismiss"),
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
