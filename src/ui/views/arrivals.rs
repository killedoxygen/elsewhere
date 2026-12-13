//! Only the active conflict gets action buttons. Keep the two versions
//! readable on every other row, including when both sizes are equal.
use super::*;
use crate::{app::Job, transfer::Conflict};

fn versions(conflict: &Conflict, narrow: bool) -> (String, String) {
    let a = &conflict.existing;
    let b = &conflict.incoming;
    if a.kind == Kind::File && b.kind == Kind::File && a.size != b.size {
        (format::bytes(a.size), format::bytes(b.size))
    } else if narrow && a.modified != b.modified && a.modified.is_some() && b.modified.is_some() {
        (
            if b.modified > a.modified {
                "Incoming is newer"
            } else {
                "Existing is newer"
            }
            .into(),
            String::new(),
        )
    } else if a.modified != b.modified && a.modified.is_some() && b.modified.is_some() {
        (format::date(a.modified), format::date(b.modified))
    } else if a.kind == Kind::File && b.kind == Kind::File {
        (format!("Both {}", format::bytes(a.size)), String::new())
    } else {
        ("Already here".into(), String::new())
    }
}

impl Desktop {
    pub(super) fn arrivals(&mut self, side: Side, cx: &Context<Self>) -> Div {
        let here = self.app.node(side);
        let mut conflicts = vec![];
        let mut failures = vec![];
        let mut running = vec![];
        let jobs = &self.app.jobs;
        for i in jobs
            .group(queue::Group::Review)
            .iter()
            .chain(jobs.group(queue::Group::Failed).iter())
            .chain(jobs.running())
        {
            let j = &jobs[i];
            let dest = match &j.status {
                Status::Conflict(_) => &mut conflicts,
                Status::Failed(_) => &mut failures,
                Status::Running if j.started.is_some_and(|t| t.elapsed().as_millis() >= 100) => {
                    &mut running
                }
                _ => continue,
            };
            if j.task.to.parent() == here {
                dest.push(i)
            }
        }
        let p = self.palette;
        let width = self.layout.pane(side);
        let narrow = width < 445.;
        let mut panel = col()
            .flex_none()
            .w_full()
            .px(px(6.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let ids: Vec<_> = conflicts
            .iter()
            .map(|&i| self.app.jobs[i].task.id)
            .collect();
        let selection = &mut self.app.view.conflict_set[side as usize];
        if ids != *selection {
            selection.clear()
        }
        let bulk = !selection.is_empty();
        let active = self.hot_conflict[side as usize]
            .filter(|id| ids.contains(id))
            .or_else(|| ids.first().copied());
        if ids.len() > 1 {
            let mut line = row()
                .w_full()
                .h(px(32.))
                .gap(px(6.))
                .justify_between()
                .pl(px(6.))
                .pr(px(4.));
            if bulk && narrow {
                line = line.flex_col().h(px(60.)).items_end().gap(px(0.))
            }
            let title = format!("Apply to all {} conflicts", ids.len());
            line = line.child(
                row()
                    .gap(px(10.))
                    .h(px(28.))
                    .flex_none()
                    .when(narrow, |r| r.w_full())
                    .child(tick(bulk, false, p))
                    .child(label(title).font_weight(STRONG).text_size(px(12.5)))
                    .tap("apply-all", cx, move |d| {
                        d.app.view.conflict_set[side as usize] =
                            if bulk { vec![] } else { ids.clone() }
                    }),
            );
            if bulk {
                line = line.child(self.answers(&conflicts, cx))
            }
            panel = panel.child(line.mb(px(4.)).border_b_1().border_color(p.line))
        }
        let count = conflicts.len() + failures.len() + running.len();
        let limit = if narrow && !bulk { 2 } else { 4 };
        for i in conflicts
            .into_iter()
            .chain(failures)
            .chain(running)
            .take(limit)
        {
            let j = &self.app.jobs[i];
            let id = j.task.id;
            let name = j.task.to.name().to_owned();
            let line = row()
                .w_full()
                .h(px(28.))
                .rounded(px(7.))
                .bg(p.selected_idle)
                .pl(px(4.))
                .pr(px(4.))
                .gap(px(8.));
            match &j.status {
                Status::Running => {
                    panel = panel.child(
                        self.running(j, !narrow)
                            .tap(("moving", i), cx, move |d| d.details(id)),
                    )
                }
                Status::Failed(error) => {
                    panel = panel.child(
                        line.child(object(jobs::icon(j)))
                            .child(
                                row()
                                    .gap(px(6.))
                                    .flex_1()
                                    .child(label(name))
                                    .child(detail(jobs::short_reason(error), p.danger))
                                    .tap(("failure", i), cx, move |d| d.details(id)),
                            )
                            .child(button("Dismiss", p).action(
                                ("dismiss", i),
                                cx,
                                Action::Cancel(i),
                            ))
                            .child(self.recovery_button(i, "again", cx)),
                    );
                }
                Status::Conflict(conflict) => {
                    let lead = Some(id) == active && !bulk;
                    let (here, incoming) = versions(conflict, narrow);
                    let mut group = col()
                        .id(("conflict", i))
                        .w_full()
                        .flex_none()
                        .bg(p.selected_idle)
                        .rounded(px(7.));
                    let mut data = row()
                        .flex_1()
                        .h_full()
                        .gap(px(6.))
                        .child(label(name).min_w(px(76.)).max_w(relative(0.58)));
                    if !narrow || lead || bulk {
                        if incoming.is_empty() {
                            data = data.child(detail(here, p.ink_3));
                        } else {
                            data = data
                                .child(detail(format!("Here {here}"), p.ink_3))
                                .child(detail(format!("Incoming {incoming}"), p.ink_2))
                        }
                    }
                    let mut line = line.child(object(jobs::icon(j))).child(data.tap(
                        "versions",
                        cx,
                        move |d| d.details(id),
                    ));
                    if lead
                        && (narrow
                            || width < 540. && conflict.existing.size == conflict.incoming.size)
                    {
                        group = group.child(line).child(
                            row()
                                .w_full()
                                .h(px(28.))
                                .justify_end()
                                .pr(px(4.))
                                .child(self.answers(&[i], cx)),
                        );
                    } else {
                        if lead {
                            line = line.child(self.answers(&[i], cx))
                        } else if !bulk {
                            line = line.child(button("Review", p).h(px(22.)).tap(
                                "review",
                                cx,
                                move |d| d.hot_conflict[side as usize] = Some(id),
                            ))
                        }
                        group = group.child(line)
                    }
                    panel = panel.child(group)
                }
                _ => {}
            }
        }
        if count > limit {
            panel = panel.child(
                detail(format!("{} more in Transfers", count - limit), p.ink_2)
                    .h(px(28.))
                    .pl(px(36.))
                    .tap("more", cx, |d| d.app.view.transfers = true),
            )
        }
        panel
    }

    fn answers(&self, indices: &[usize], cx: &Context<Self>) -> Div {
        let p = self.palette;
        let list: Vec<&Job> = indices.iter().map(|&i| &self.app.jobs[i]).collect();
        let ids: Vec<_> = list.iter().map(|j| j.task.id).collect();
        let mut group = row().flex_none().h(px(28.)).gap(px(4.));
        for (choice, title) in [
            (Answer::Skip, "Skip"),
            (Answer::Replace, "Replace"),
            (Answer::Merge, "Merge"),
            (Answer::KeepBoth, "Keep both"),
        ] {
            if !list.iter().all(|j| choice.applies(j, ids.len() > 1)) {
                continue;
            }
            let b = match choice {
                Answer::KeepBoth => primary(title, p),
                Answer::Skip => button(title, p).text_color(p.ink_2),
                _ => button(title, p).bg(p.pill).font_weight(STRONG),
            };
            group = group.child(b.h(px(22.)).px(px(7.)).action(
                title,
                cx,
                Action::Answer(ids.clone(), choice),
            ));
        }
        group
    }
}
