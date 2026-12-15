//! Everything that is crossing, grouped by where it is going. It is rarely needed: a file
//! in flight shows on its own row in the folder it is headed for. This list is one key
//! away for the rest.
use super::*;
use crate::model::Group;
use crate::model::{Batch, Job};
use engine::transfer::Node;
use kit::{answer, caps, format, heading};
use std::{ops::Range, sync::atomic::Ordering::Relaxed};
use words::jobs;

/// One line of the list. Every line is one row high, so a long queue scrolls for free.
#[derive(Clone)]
enum Line {
    /// Where a group is going, and how it is getting on.
    Going(String, String),
    Job(usize),
    /// Several in one group are asking: answer them all at once.
    Asking(Vec<u64>),
    /// Why the transfer above did not arrive.
    Why(usize),
    Edits,
    Arrived,
}

/// The place a transfer is going, as a group's heading names it.
fn going_to(app: &crate::model::Model, to: &Node) -> String {
    match to.host() {
        Some(host) => format!("To {}", words::paths::host_label(&app.book, host)),
        None => "To this computer".into(),
    }
}

/// "about 20 seconds", "about 3 minutes".
fn about(seconds: f64) -> String {
    if seconds < 90. {
        format!("about {} seconds", (seconds.max(1.) / 5.).ceil() as u64 * 5)
    } else if seconds < 5400. {
        format!("about {} minutes", (seconds / 60.).round() as u64)
    } else {
        format!("about {} hours", (seconds / 3600.).round() as u64)
    }
}

impl Desktop {
    /// The lines of the list as it stands this frame.
    fn transfer_lines(&self) -> Vec<Line> {
        let app = &self.app;
        let list = &app.jobs;
        // Unfinished transfers, in the order their destinations first appear.
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        let mut destinations = std::collections::HashMap::new();
        for group in [Group::Review, Group::Failed, Group::Active, Group::Paused] {
            for index in list.group(group).iter() {
                let to = going_to(app, &list[index].task.to);
                let pos = destinations.entry(to).or_insert_with_key(|name| {
                    groups.push((name.clone(), Vec::new()));
                    groups.len() - 1
                });
                groups[*pos].1.push(index);
            }
        }
        let mut lines = Vec::new();
        if self.pending_edits().next().is_some() {
            lines.push(Line::Edits);
        }
        for (to, indices) in groups {
            let running: Vec<&Job> = indices
                .iter()
                .map(|&i| &list[i])
                .filter(|job| matches!(job.status, Status::Running))
                .collect();
            let note = if running.is_empty() {
                if indices
                    .iter()
                    .all(|&i| matches!(list[i].status, Status::Paused))
                {
                    "Paused".to_owned()
                } else {
                    String::new()
                }
            } else {
                let rate: u64 = running.iter().map(|job| jobs::rate(job)).sum();
                let left: u64 = running
                    .iter()
                    .map(|job| {
                        let size = job.progress.source.get().map_or(0, |meta| meta.size);
                        size.saturating_sub(job.progress.bytes.load(Relaxed))
                    })
                    .sum();
                // Only what is moving has a known size: say how long when nothing waits.
                let all_moving = indices.len() == running.len();
                match (rate, all_moving && left > 0) {
                    (0, _) => String::new(),
                    (rate, true) => format!(
                        "{}/s, {}",
                        format::bytes(rate),
                        about(left as f64 / rate as f64)
                    ),
                    (rate, false) => format!("{}/s", format::bytes(rate)),
                }
            };
            lines.push(Line::Going(to, note));
            let asking: Vec<u64> = indices
                .iter()
                .map(|&i| &list[i])
                .filter(|job| matches!(job.status, Status::Conflict(_)))
                .map(|job| job.task.id)
                .collect();
            // The shelf is too narrow for three answers on one line: there each is
            // answered where it is asked.
            if asking.len() > 1 && !self.view.shelf {
                lines.push(Line::Asking(asking));
            }
            for index in indices {
                lines.push(Line::Job(index));
                if matches!(list[index].status, Status::Failed(_)) {
                    lines.push(Line::Why(index));
                }
            }
        }
        let finished = list.group(Group::Finished);
        if !finished.is_empty() {
            lines.push(Line::Arrived);
            // The newest first.
            let mut done: Vec<usize> = finished.iter().collect();
            done.reverse();
            lines.extend(done.into_iter().map(Line::Job));
        }
        lines
    }

    /// The list over the window, for when the shelf is not there to hold it.
    pub(super) fn transfers_popover(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let panel = surface(p, kit::Layer::Popover)
            .absolute()
            .right(px(10.))
            .p(px(metric::INSET))
            .w(px((self.layout.width - 20.).min(336.)))
            .max_h(px(self.layout.height - workspace::RAIL - 18.))
            .on_mouse_down_out(cx.listener(|d, _, _, cx| {
                if d.menu.is_none() {
                    d.view.transfers = false;
                }
                cx.notify()
            }))
            .child(self.transfers_list(cx));
        div().absolute().inset_0().occlude().child(popover(
            "transfer-panel",
            panel,
            true,
            workspace::RAIL + 4.,
        ))
    }

    pub(super) fn transfers_list(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let lines = self.transfer_lines();
        if lines.is_empty() {
            return col().flex_1().px(px(8.)).py(px(10.)).child(self.sentence(
                "Nothing is crossing.",
                "A file on its way shows on its own row, in the folder it is headed for.",
            ));
        }
        let count = lines.len();
        // In the shelf the list fills what is left; over the window it is as tall as it needs.
        let height = if self.view.shelf {
            None
        } else {
            Some((count as f32 * metric::ROW).min(self.layout.height - workspace::RAIL - 76.))
        };
        let list = uniform_list(
            "transfers",
            count,
            cx.processor(move |this, range: Range<usize>, _, cx| {
                range
                    .filter_map(|i| lines.get(i).cloned())
                    .map(|line| this.transfer_line(line, cx))
                    .collect()
            }),
        )
        .w_full();
        let list = match height {
            Some(height) => list.h(px(height)).flex_none(),
            None => list.flex_1(),
        };
        let mut body = col().flex_1().min_h_0().child(list);
        let busy = self.app.busy();
        let paused = !self.app.jobs.group(Group::Paused).is_empty();
        if busy || paused {
            let (icon, words, batch) = if busy {
                (Icon::Clock, "Pause everything", Batch::Pause)
            } else {
                (Icon::ArrowRight, "Carry on", Batch::Resume)
            };
            // The shelf has no room for the keys beside the words: the tooltip says them.
            let line = self.transfer_face().glyph(icon, p.ink_2).name(words);
            let line = if self.view.shelf {
                line
            } else {
                line.trail(caps(self.app.preferences.shortcuts.label("Ctrl ."), p))
            };
            body = body.child(
                line.into_row()
                    .mt(px(4.))
                    .action("pause-or-carry-on", cx, Action::Batch(batch))
                    .tooltip(hint(self.keys(words, "."), p))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|d, e: &MouseDownEvent, _, cx| {
                            d.open_menu(Menu::Transfers, e.position);
                            cx.notify()
                        }),
                    ),
            );
        }
        body
    }

    /// A line of this list, on the ground it is shown on: the shelf, or over the window.
    fn transfer_face(&self) -> kit::Line {
        let line = kit::line(self.palette);
        if self.view.shelf {
            line.aside()
        } else {
            line.raised()
        }
    }

    fn transfer_line(&self, line: Line, cx: &Context<Self>) -> AnyElement {
        let p = self.palette;
        match line {
            Line::Going(to, note) => heading(to, p)
                .child(caption(note, p).flex_none())
                .into_any_element(),
            Line::Edits => self
                .transfer_face()
                .glyph(Icon::Open, p.ink_2)
                .name("Saved edits")
                .trail(answer("Review", false, false, p).bg(p.pill))
                .into_row()
                .tap("review-edits", cx, |d: &mut Self| d.ask(Dialog::Edits, ""))
                .into_any_element(),
            Line::Arrived => heading("Arrived", p)
                .child(caption("Clear", p).text_color(p.ink_2).flex_none().action(
                    "clear-arrived",
                    cx,
                    Action::ClearFinished,
                ))
                .into_any_element(),
            Line::Asking(ids) => {
                use crate::model::Answer;
                let jobs: Vec<&Job> = ids
                    .iter()
                    .filter_map(|&id| self.app.jobs.find(id).map(|(_, job)| job))
                    .collect();
                // One answer for all of them has to land them in one folder.
                let together = jobs.first().is_some_and(|first| {
                    let folder = first.task.to.parent();
                    jobs.iter().all(|job| job.task.to.parent() == folder)
                });
                let mut line = self
                    .transfer_face()
                    .still()
                    .icon_kept()
                    .name(format!("{} conflicts", ids.len()));
                for (reply, title) in [
                    (Answer::Skip, "Skip"),
                    (Answer::Replace, "Replace"),
                    (Answer::KeepBoth, "Keep both"),
                ] {
                    if together && jobs.iter().all(|job| reply.applies(job, true)) {
                        line = line.trail(
                            answer(title, reply == Answer::KeepBoth, reply == Answer::Skip, p)
                                .action(title, cx, Action::Answer(ids.clone(), reply)),
                        );
                    }
                }
                line.into_row().into_any_element()
            }
            Line::Why(index) => {
                let blank = || div().h(px(metric::ROW)).into_any_element();
                let Some(job) = self.app.jobs.get(index) else {
                    return blank();
                };
                let Status::Failed(error) = &job.status else {
                    return blank();
                };
                let id = job.task.id;
                self.transfer_face()
                    .icon_kept()
                    .note(Some(format!("It {}.", jobs::short_reason(error)).into()))
                    .into_row()
                    .tap(("why", id), cx, move |d: &mut Self| d.details(id))
                    .tooltip(hint(error.clone(), p))
                    .into_any_element()
            }
            Line::Job(index) => self.transfer_row(index, cx).into_any_element(),
        }
    }

    /// Open the sheet about one transfer.
    pub(super) fn details(&mut self, id: u64) {
        if let Some((_, job)) = self.app.jobs.find(id) {
            let name = crate::model::copy_name(job.task.to.name());
            self.ask(Dialog::Transfer(id), name)
        }
    }

    /// One transfer: what it is, and at the line's end how it is getting on or the one
    /// thing to do about it.
    fn transfer_row(&self, index: usize, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let Some(job) = self.app.jobs.get(index) else {
            return div().h(px(metric::ROW)).id(("no-job", index));
        };
        let id = job.task.id;
        let line = self
            .transfer_face()
            .object(jobs::icon(job))
            .name(job.task.to.name().to_owned());
        // One thing to press about a transfer that cannot go on by itself.
        let press = |title: &'static str| answer(title, false, false, p).bg(p.pill);
        let line = match &job.status {
            Status::Running => {
                let pace = jobs::pace(job);
                line.held(true)
                    .fill(
                        pace.fraction.map(|share| (id, share)),
                        self.app.preferences.reduce_motion,
                    )
                    .trail(
                        detail(pace.phase.map_or(pace.amount, String::from), p.accent).flex_none(),
                    )
            }
            Status::Conflict(_) => {
                line.trail(
                    press("Review").tap(("answer", id), cx, move |d: &mut Self| d.details(id)),
                )
            }
            Status::Failed(_) => {
                let start_over = job.restart_required;
                line.trail(press(if start_over { "Look" } else { "Try again" }).tap(
                    ("again", id),
                    cx,
                    move |d: &mut Self| {
                        if start_over {
                            d.details(id)
                        } else if let Some((index, _)) = d.app.jobs.find(id) {
                            d.apply(Action::Retry(index, false))
                        }
                    },
                ))
            }
            status => {
                let done = matches!(status, Status::Done);
                let words = match status {
                    Status::Waiting => jobs::waiting(job),
                    Status::Paused => "Paused".into(),
                    Status::Canceled => "Stopped".into(),
                    // The shelf is narrow: there the size alone leaves the name its room.
                    _ if self.view.shelf => format::bytes(job.transferred),
                    _ => {
                        let place = match (job.task.from.host(), job.task.to.host()) {
                            (Some(host), None) | (_, Some(host)) => {
                                words::paths::host_label(&self.app.book, host)
                            }
                            _ => "here".into(),
                        };
                        format!("{place}, {}", format::bytes(job.transferred))
                    }
                };
                line.quiet(!done).trail(caption(words, p).flex_none())
            }
        };
        line.into_row().tap(("job", id), cx, move |d: &mut Self| {
            // Resolve the stable ID again because clearing history can move rows.
            if let Some((index, job)) = d.app.jobs.find(id)
                && matches!(job.status, Status::Done)
            {
                if !d.view.shelf {
                    d.view.transfers = false;
                }
                d.apply(Action::Visit(index))
            } else {
                d.details(id)
            }
        })
    }
}
