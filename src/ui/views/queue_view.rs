use super::*;
use queue::{Group, Item};
use std::ops::Range;

impl Desktop {
    pub(super) fn running(&self, job: &crate::app::Job, wide: bool) -> Div {
        let p = self.palette;
        let pace = jobs::pace(job);
        let mut line = row()
            .w_full()
            .h(px(metric::ROW))
            .relative()
            .overflow_hidden()
            .bg(p.selected_idle)
            .rounded(px(7.));
        if let Some(fraction) = pace.fraction {
            line = line.child(progress_fill(
                job.task.id,
                fraction,
                Rgba {
                    a: 0.18,
                    ..p.accent_fill
                },
                self.app.view.preferences.reduce_motion,
            ));
        }
        line.child(
            row()
                .relative()
                .size_full()
                .pl(px(if wide { 4. } else { 6. }))
                .pr(px(8.))
                .gap(px(if wide { 8. } else { 6. }))
                .child(object(jobs::icon(job)).opacity(if wide { 0.6 } else { 1. }))
                .child(
                    label(job.task.to.name().to_owned())
                        .flex_1()
                        .text_color(if wide { p.ink_2 } else { p.ink }),
                )
                .child(detail(
                    pace.phase.map_or(pace.amount, String::from),
                    p.accent,
                ))
                .when(wide && pace.phase.is_none(), |s| {
                    s.child(
                        detail(
                            if job.task.upload() {
                                "Uploading"
                            } else {
                                "Downloading"
                            },
                            p.ink_2,
                        )
                        .w(px(96.)),
                    )
                }),
        )
    }
}
impl Desktop {
    pub(in crate::ui) fn queue_overlay(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        div().absolute().inset_0().occlude().child(
            surface(p)
                .absolute()
                .bottom(px(44.))
                .right(px(10.))
                .p(px(8.))
                .w(px(300.))
                .h(px((self.layout.height - 58.).min(480.)))
                .on_mouse_down_out(cx.listener(|d, _, _, cx| {
                    d.app.view.transfers = false;
                    cx.notify()
                }))
                .child(
                    row()
                        .justify_between()
                        .pl(px(8.))
                        .child(label("Transfers").font_weight(STRONG))
                        .child(
                            control(Icon::Close, p)
                                .tap("close-queue", cx, |d| d.app.view.transfers = false),
                        ),
                )
                .child(self.queue(cx)),
        )
    }
    pub(super) fn queue(&self, cx: &Context<Self>) -> Div {
        let n = queue::len(&self.app.jobs);
        let area = col().flex_1();
        if n == 0 {
            let p = self.palette;
            return area
                .items_center()
                .justify_center()
                .gap(px(6.))
                .child(glyph(Icon::Transfers, p.ink_3).size(px(30.)))
                .child(label("No transfers yet").font_weight(STRONG))
                .child(
                    div()
                        .text_center()
                        .text_color(p.ink_2)
                        .text_size(px(12.))
                        .px(px(8.))
                        .child("Uploads and downloads will appear here."),
                );
        }
        area.child(
            uniform_list(
                "queue",
                n,
                cx.processor(move |this, range: Range<usize>, _, cx| {
                    range
                        .filter_map(|i| queue::item(&this.app.jobs, i))
                        .map(|item| match item {
                            Item::Header(group, count) => this.queue_header(group, count, cx),
                            Item::Job(index) => this.queue_row(index, cx),
                        })
                        .collect()
                }),
            )
            .size_full(),
        )
    }
    fn queue_header(&self, g: Group, count: usize, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let (title, action) = match g {
            Group::Review => (format!("{count} for review"), None),
            Group::Failed => ("Didn’t arrive".into(), None),
            Group::Active => (
                format!("{count} left"),
                Some(("Pause all", Action::Batch(Batch::Pause))),
            ),
            Group::Paused => (
                format!("{count} paused"),
                Some(("Resume all", Action::Batch(Batch::Resume))),
            ),
            Group::Finished => (
                jobs::finished_caption(&self.app.jobs),
                Some(("Clear", Action::ClearFinished)),
            ),
        };
        let mut line = row()
            .h(px(28.))
            .px(px(8.))
            .w_full()
            .gap(px(8.))
            .child(caption(title, p));
        if g == Group::Active
            && let Some(rate) = jobs::total_rate(&self.app.jobs)
        {
            line = line.child(caption(rate, p).text_color(p.ink_2))
        }
        line = line.child(div().flex_1());
        if let Some((name, a)) = action {
            line = line.child(
                caption(name, p)
                    .text_color(p.ink_2)
                    .flex_none()
                    .action(name, cx, a)
                    .when(g == Group::Active, |s| {
                        s.on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|d, e: &MouseDownEvent, _, cx| {
                                d.open_menu(Menu::Batch, e.position);
                                cx.notify()
                            }),
                        )
                    }),
            );
        }
        line
    }
    pub(super) fn details(&mut self, id: u64) {
        if let Some((_, job)) = self.app.jobs.find(id) {
            self.ask(
                Dialog::Transfer(id),
                crate::app::copy_name(job.task.to.name()),
            )
        }
    }
    fn queue_row(&self, i: usize, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let Some(job) = self.app.jobs.get(i) else {
            return div().h(px(28.));
        };
        let id = job.task.id;
        let done = matches!(job.status, Status::Done);
        let mut area = row().h(px(28.)).w_full();
        let line = if matches!(job.status, Status::Running) {
            self.running(job, false)
        } else {
            let text = match &job.status {
                Status::Waiting => jobs::waiting(job),
                Status::Canceled => "Canceled".to_owned(),
                Status::Paused => "Paused".into(),
                Status::Done => format::bytes(job.transferred),
                Status::Conflict(_) => "Review".into(),
                _ => String::new(),
            };
            row()
                .flex_1()
                .h_full()
                .pl(px(6.))
                .pr(px(8.))
                .gap(px(6.))
                .rounded(px(7.))
                .hover(move |s| s.bg(p.hover_side))
                .child(object(jobs::icon(job)))
                .child(label(job.task.to.name().to_owned()).flex_1())
                .child(caption(text, p).flex_none())
        };
        area = area.child(line.tap(("job", id), cx, move |d| {
            if done {
                if let Some((index, _)) = d.app.jobs.find(id) {
                    if !d.app.view.sidebar_visible {
                        d.app.view.transfers = false
                    }
                    d.app.apply(Action::Visit(index))
                }
            } else {
                d.details(id)
            }
        }));
        if matches!(job.status, Status::Failed(_)) {
            area = area.child(self.recovery_button(i, "retry", cx));
        }
        area
    }

    pub(super) fn recovery_button(
        &self,
        i: usize,
        key: &'static str,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette;
        let job = &self.app.jobs[i];
        let id = job.task.id;
        let review = job.restart_required;
        button(if review { "Review" } else { "Retry" }, p)
            .bg(p.pill)
            .h(px(22.))
            .tap((key, i), cx, move |d| {
                if review {
                    d.details(id)
                } else if let Some((index, _)) = d.app.jobs.find(id) {
                    d.app.apply(Action::Retry(index, false))
                }
            })
    }
}
