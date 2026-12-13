//! Everything that is crossing, grouped by where it is going. It is rarely needed: a file
//! in flight shows on its own row in the folder it is headed for. This list is one key
//! away for the rest.
use super::*;
use crate::model::Group;
use crate::model::{Batch, Job};
use engine::transfer::Node;
use kit::{cap, format, object, progress_fill};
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
        for group in [Group::Review, Group::Failed, Group::Active, Group::Paused] {
            for index in list.group(group).iter() {
                let to = going_to(app, &list[index].task.to);
                match groups.iter_mut().find(|(name, _)| *name == to) {
                    Some((_, jobs)) => jobs.push(index),
                    None => groups.push((to, vec![index])),
                }
            }
        }
        let mut lines = Vec::new();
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
            if asking.len() > 1 {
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
        div().absolute().inset_0().occlude().child(
            surface(p)
                .absolute()
                .top(px(workspace::RAIL + 4.))
                .right(px(10.))
                .p(px(6.))
                .w(px((self.layout.width - 20.).min(336.)))
                .max_h(px(self.layout.height - workspace::RAIL - 18.))
                .on_mouse_down_out(cx.listener(|d, _, _, cx| {
                    if d.menu.is_none() {
                        d.view.transfers = false;
                    }
                    cx.notify()
                }))
                .child(self.transfers_list(cx)),
        )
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
                let lines = this.transfer_lines();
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
            let command = if cfg!(target_os = "macos") {
                "⌘"
            } else {
                "Ctrl"
            };
            body = body.child(
                row()
                    .h(px(metric::ROW))
                    .flex_none()
                    .mt(px(4.))
                    .px(px(6.))
                    .gap(px(6.))
                    .rounded(px(7.))
                    .hover(move |s| s.bg(p.hover))
                    .child(glyph(icon, p.ink_2))
                    .child(label(words).flex_1())
                    .child(cap(command, p))
                    .child(cap(".", p))
                    .action("pause-or-carry-on", cx, Action::Batch(batch))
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

    fn transfer_line(&self, line: Line, cx: &Context<Self>) -> AnyElement {
        let p = self.palette;
        let heading = |title: String| {
            row()
                .h(px(metric::ROW))
                .w_full()
                .px(px(8.))
                .gap(px(8.))
                .child(caption(title, p))
                .child(div().flex_1())
        };
        match line {
            Line::Going(to, note) => heading(to)
                .child(caption(note, p).flex_none())
                .into_any_element(),
            Line::Arrived => heading("Arrived".into())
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
                let mut line = row()
                    .h(px(metric::ROW))
                    .w_full()
                    .pl(px(8.))
                    .pr(px(2.))
                    .gap(px(4.))
                    .child(label(format!("{} are asking", ids.len())).flex_1());
                for (answer, title) in [
                    (Answer::Skip, "Skip"),
                    (Answer::Replace, "Replace"),
                    (Answer::KeepBoth, "Keep both"),
                ] {
                    if !together || !jobs.iter().all(|job| answer.applies(job, true)) {
                        continue;
                    }
                    let face = if answer == Answer::KeepBoth {
                        primary(title, p)
                    } else {
                        button(title, p).font_weight(STRONG)
                    };
                    line = line.child(face.h(px(22.)).px(px(8.)).action(
                        title,
                        cx,
                        Action::Answer(ids.clone(), answer),
                    ));
                }
                line.into_any_element()
            }
            Line::Why(index) => {
                let Some(job) = self.app.jobs.get(index) else {
                    return div().h(px(metric::ROW)).into_any_element();
                };
                let Status::Failed(error) = &job.status else {
                    return div().h(px(metric::ROW)).into_any_element();
                };
                let id = job.task.id;
                let reason = jobs::short_reason(error);
                row()
                    .h(px(metric::ROW))
                    .w_full()
                    .pl(px(36.))
                    .pr(px(8.))
                    .child(detail(format!("It {reason}."), p.ink_3))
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

    /// Take the user to the row a transfer is asking on, or to its sheet if it has none.
    fn go_answer(&mut self, id: u64) {
        let Some((index, job)) = self.app.jobs.find(id) else {
            return;
        };
        if job.edit.is_some() {
            return self.details(id);
        }
        if !self.view.shelf {
            self.view.transfers = false;
        }
        self.apply(Action::Visit(index));
    }

    fn transfer_row(&self, index: usize, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let Some(job) = self.app.jobs.get(index) else {
            return div().h(px(metric::ROW));
        };
        let id = job.task.id;
        let name = job.task.to.name().to_owned();
        let mut line = row()
            .relative()
            .flex_1()
            .h_full()
            .pl(px(6.))
            .pr(px(8.))
            .gap(px(6.))
            .rounded(px(7.))
            .overflow_hidden();
        let mut area = row().h(px(metric::ROW)).w_full().gap(px(4.));
        match &job.status {
            Status::Running => {
                let pace = jobs::pace(job);
                if let Some(share) = pace.fraction {
                    line = line.child(progress_fill(
                        id,
                        share,
                        p.selected,
                        self.app.preferences.reduce_motion,
                    ));
                }
                line = line
                    .bg(p.selected_idle)
                    .child(object(jobs::icon(job)))
                    .child(label(name).flex_1())
                    .child(
                        detail(pace.phase.map_or(pace.amount, String::from), p.accent).flex_none(),
                    );
                area.child(line.tap(("job", id), cx, move |d: &mut Self| d.details(id)))
            }
            Status::Conflict(_) => {
                line = line
                    .child(object(jobs::icon(job)))
                    .child(label(name).flex_1());
                area = area.child(line.tap(("job", id), cx, move |d: &mut Self| d.details(id)));
                area.child(
                    button("Answer", p)
                        .bg(p.pill)
                        .font_weight(STRONG)
                        .h(px(22.))
                        .tap(("answer", id), cx, move |d: &mut Self| d.go_answer(id)),
                )
            }
            Status::Failed(_) => {
                let start_over = job.restart_required;
                line = line
                    .child(object(jobs::icon(job)))
                    .child(label(name).flex_1());
                area = area.child(line.tap(("job", id), cx, move |d: &mut Self| d.details(id)));
                area.child(
                    button(if start_over { "Look" } else { "Try again" }, p)
                        .bg(p.pill)
                        .font_weight(STRONG)
                        .h(px(22.))
                        .tap(("again", id), cx, move |d: &mut Self| {
                            if start_over {
                                d.details(id)
                            } else if let Some((index, _)) = d.app.jobs.find(id) {
                                d.apply(Action::Retry(index, false))
                            }
                        }),
                )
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
                line = line
                    .hover(move |s| s.bg(p.hover))
                    .child(object(jobs::icon(job)).when(!done, |i| i.opacity(0.6)))
                    .child(label(name).flex_1().when(!done, |l| l.text_color(p.ink_2)))
                    .child(caption(words, p).flex_none());
                area.child(line.tap(("job", id), cx, move |d: &mut Self| {
                    if done { d.go_answer(id) } else { d.details(id) }
                }))
            }
        }
    }
}
