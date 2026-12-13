use super::*;
use crate::app::Preview;

impl Desktop {
    pub(super) fn preview(&self, side: Side, node: Node, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let h = (self.layout.height - 172.).min(540.);
        let mut footer = row()
            .gap(px(8.))
            .child(self.place(paths::of(&self.app, &node.parent())).flex_1());
        let content = match &self.app.preview[side as usize] {
            Preview::Text(words, more) => {
                footer =
                    footer.child(
                        button("Open in editor", p).tap("edit-preview", cx, move |d| {
                            d.dismiss();
                            d.app.apply(Action::EditFile(node.clone()))
                        }),
                    );
                col().max_h(px(h)).child(
                    div()
                        .id("text-preview")
                        .overflow_y_scroll()
                        .line_height(px(19.))
                        .child(words.clone())
                        .when(*more, |s| {
                            s.child(caption("Showing the beginning of the file", p).mt(px(12.)))
                        }),
                )
            }
            Preview::Picture(image) => {
                let native = image.size(0);
                col()
                    .items_center()
                    .h(px(h.min(native.height.0 as f32)))
                    .child(
                        img(image.clone())
                            .size_full()
                            .max_w(px(native.width.0 as f32))
                            .object_fit(ObjectFit::Contain),
                    )
            }
            Preview::Details(text) => div().child(text.clone()),
            _ => detail("Loading preview…", p.ink_2),
        };
        col().gap(px(12.)).child(content).child(footer)
    }
    pub(super) fn edits(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let mut rows = col()
            .gap(px(12.))
            .max_h(px(self.layout.height - 156.))
            .id("open-edits")
            .overflow_y_scroll();
        if self.app.edits.is_empty() {
            rows = rows.child(detail("No open edits", p.ink_2));
        }
        for (&id, edit) in &self.app.edits {
            let file = &edit.copy.original;
            let state = if let Some(task) = edit.uploading {
                match self.app.jobs.find(task).map(|(_, job)| &job.status) {
                    Some(Status::Running) => "Uploading",
                    Some(Status::Paused) => "Paused",
                    Some(Status::Waiting) => "Waiting",
                    _ => "Check Transfers",
                }
            } else if edit.pending.is_some() {
                "Waiting to reconnect"
            } else if edit.unsynced {
                "Local changes only"
            } else {
                "Saved"
            };
            rows = rows.child(
                row()
                    .gap(px(6.))
                    .flex_none()
                    .child(
                        col()
                            .flex_1()
                            .child(label(file.name().to_owned()))
                            .child(self.place(paths::of(&self.app, &file.parent()))),
                    )
                    .child(detail(state, p.ink_2))
                    .child(control(Icon::Open, p).action(
                        ("open", id),
                        cx,
                        Action::EditFile(file.clone()),
                    ))
                    .child(control(Icon::Folder, p).action(
                        ("reveal", id),
                        cx,
                        Action::Reveal(edit.copy.directory.path().to_owned()),
                    ))
                    .child(control(Icon::Close, p).action(("stop", id), cx, Action::StopEdit(id))),
            );
        }
        col().child(rows)
    }
    pub(super) fn transfer_details(&self, id: u64, cx: &Context<Self>) -> (String, f32, Div) {
        let p = self.palette;
        let Some((i, job)) = self.app.jobs.find(id) else {
            return ("Transfer removed".into(), 340., div());
        };
        let name = job.task.to.name();
        let mut body = col().gap(px(8.));
        let mut actions = row().gap(px(4.)).justify_end().flex_none();
        let finish = |item: Div, key: &'static str, action: Action| {
            item.tap(key, cx, move |d| {
                d.dismiss();
                d.app.apply(action.clone())
            })
        };
        if let Status::Conflict(conflict) = &job.status {
            if let Some(site) = job
                .task
                .to
                .host()
                .and_then(|host| self.app.book.production_site(host))
            {
                body = body.child(
                    label(format!("Production  /  {}", site.name))
                        .text_color(p.danger)
                        .font_weight(STRONG),
                );
            }
            let incoming = &conflict.incoming;
            let existing = &conflict.existing;
            let folders = incoming.kind == Kind::Folder && existing.kind == Kind::Folder;
            let files = incoming.kind == Kind::File && existing.kind == Kind::File;
            body = body.child(self.place(paths::of(&self.app, &job.task.to.parent())));
            for (what, stamp) in [("Incoming", incoming), ("Existing", existing)] {
                let size = match stamp.kind {
                    Kind::File => format::bytes(stamp.size),
                    Kind::Folder => "Folder".into(),
                    _ => "Special file".into(),
                };
                body = body.child(
                    row()
                        .gap(px(8.))
                        .h(px(24.))
                        .child(object(explorer::view::object_for(name, stamp.kind)))
                        .child(label(what).flex_1())
                        .child(detail(size, p.ink_2))
                        .child(
                            detail(format::date(stamp.modified), p.ink_2)
                                .w(px(100.))
                                .text_right(),
                        ),
                );
            }
            let reason = if folders {
                "Merge adds missing files. Replace also overwrites matching files in every subfolder."
            } else if job.edit.is_some() {
                "The remote file changed while you were editing your copy."
            } else if job.task.root.is_some() {
                "The destination changed after you compared the folders."
            } else if job.task.guard.is_some() {
                "The destination changed again. Review both versions before replacing."
            } else {
                ""
            };
            if !reason.is_empty() {
                body = body.child(div().text_color(p.ink_2).child(reason))
            }
            let value = &self.app.view.prompt;
            let valid = value != name && job.task.to.parent().child(value).is_ok();
            body = body
                .child(
                    row()
                        .child(caption("Keep both as", p).flex_1())
                        .when(!valid, |s| {
                            s.child(detail("Choose a different name", p.danger))
                        }),
                )
                .child(field(p).child(self.input.clone()));
            actions = actions
                .child(finish(button("Skip", p), "skip", Action::Cancel(i)))
                .child(div().flex_1());
            if folders || files {
                actions = actions.child(finish(
                    button("Replace", p).text_color(p.danger),
                    "replace",
                    Action::Resolve(i, Policy::Replace, None),
                ));
            }
            if folders {
                actions = actions.child(finish(
                    button("Merge", p).bg(p.pill),
                    "merge",
                    Action::Resolve(i, Policy::SkipExisting, None),
                ));
            }
            actions = actions.child(
                primary("Keep both", p)
                    .when(!valid, |s| s.opacity(0.45))
                    .tap("keep-both", cx, Self::submit),
            );
        } else {
            if job.edit.is_none() {
                body = body
                    .child(caption("From", p))
                    .child(self.place(paths::of(&self.app, &job.task.from.parent())));
            }
            body = body
                .child(caption("To", p))
                .child(self.place(paths::of(&self.app, &job.task.to.parent())));
            if matches!(job.status, Status::Done) {
                let verification = if job.verified > 0 {
                    format!("{} verified by content", job.verified)
                } else {
                    "No full read-back".to_owned()
                };
                body = body.child(detail(
                    format!(
                        "{} ms, {} retries, {verification}",
                        job.elapsed_ms, job.interruptions
                    ),
                    p.ink_2,
                ));
                if let Some(digest) = job.sha256.clone() {
                    body = body.child(
                        row()
                            .gap(px(8.))
                            .child(detail(format!("SHA-256  {}", digest), p.ink_2).flex_1())
                            .child(
                                button("Copy hash", p)
                                    .id("copy-hash")
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            digest.clone(),
                                        ))
                                    })),
                            ),
                    );
                }
            }
            let words = match &job.status {
                Status::Running => {
                    let pace = jobs::pace(job);
                    let remaining = job
                        .progress
                        .checking
                        .load(std::sync::atomic::Ordering::Relaxed);
                    if remaining > 0 {
                        format!(
                            "Checking saved data with {} left to verify",
                            format::bytes(remaining)
                        )
                    } else if pace.phase.is_some() {
                        "Finishing the copy".into()
                    } else {
                        format!("Copying {} at {}", pace.amount, pace.rate)
                    }
                }
                Status::Waiting => jobs::waiting(job),
                Status::Paused => format!("Paused after {}", jobs::bytes_moved(job)),
                Status::Done => format!("Copied {}", format::bytes(job.transferred)),
                Status::Canceled => "Canceled".to_owned(),
                Status::Failed(error) => error.clone(),
                Status::Conflict(_) => unreachable!(),
            };
            body = body.child(
                div()
                    .max_h(px(100.))
                    .id("job-status")
                    .overflow_y_scroll()
                    .child(words),
            );
            if job.retained() || matches!(job.status, Status::Failed(_)) {
                actions = actions.child(finish(
                    button("Cancel transfer", p).text_color(p.danger),
                    "cancel-job",
                    Action::Cancel(i),
                ));
            }
            match job.status {
                Status::Running | Status::Waiting => {
                    actions = actions.child(finish(primary("Pause", p), "pause", Action::Pause(i)))
                }
                Status::Failed(_) if job.restart_required => {
                    actions = actions.child(finish(
                        primary("Start over", p),
                        "restart",
                        Action::Retry(i, true),
                    ))
                }
                Status::Failed(_) | Status::Paused => {
                    if job.task.resume {
                        actions = actions.child(finish(
                            button("Start over", p),
                            "restart",
                            Action::Retry(i, true),
                        ))
                    }
                    actions = actions.child(finish(
                        primary(if job.task.resume { "Resume" } else { "Retry" }, p),
                        "resume",
                        Action::Retry(i, false),
                    ))
                }
                Status::Done => {
                    actions = actions.child(finish(
                        primary("Show in folder", p),
                        "visit",
                        Action::Visit(i),
                    ))
                }
                _ => {}
            }
        }
        (name.to_owned(), 448., body.child(actions.mt(px(6.))))
    }
}
