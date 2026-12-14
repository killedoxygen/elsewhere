//! One transfer in full: where from, where to, how it is getting on, and what can be done
//! about it. Also the files that are open in the user's own editor.
use super::*;
use kit::format;
use std::sync::atomic::Ordering::Relaxed;
use words::jobs;

impl Desktop {
    /// Keep a short location next to its preposition, even for Home.
    fn place_line(&self, title: &'static str, node: &engine::transfer::Node) -> Div {
        self.sentence(title, words::paths::sentence(&self.app, node))
    }

    pub(super) fn edits(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let mut rows = col()
            .max_h(px((self.layout.height - 216.).max(metric::ROW)))
            .id("open-edits")
            .overflow_y_scroll();
        for (&id, edit) in &self.app.edits {
            let file = &edit.copy.original;
            let state = if let Some(task) = edit.uploading {
                match self.app.jobs.find(task).map(|(_, job)| &job.status) {
                    Some(Status::Running) => "being sent back",
                    Some(Status::Paused) => "paused on its way back",
                    Some(Status::Waiting) => "waiting to be sent back",
                    _ => "needs review in Transfers",
                }
            } else if edit.pending.is_some() {
                "saved in your editor"
            } else {
                "as you last saved it"
            };
            let icon = explorer::view::object_for(file.name(), explorer::Kind::File, true);
            let about = if edit.pending.is_some() && edit.uploading.is_none() {
                row()
                    .gap(px(4.))
                    .flex_none()
                    .child(kit::answer("Discard", false, true, p).tap(
                        ("discard", id),
                        cx,
                        move |d: &mut Self| d.app.discard_edit(id),
                    ))
                    .child(kit::answer("Upload changes", true, false, p).tap(
                        ("upload", id),
                        cx,
                        move |d: &mut Self| d.app.upload_edit(id),
                    ))
            } else {
                row()
                    .flex_none()
                    .gap(px(2.))
                    .child(
                        control(Icon::Open, p)
                            .size(px(24.))
                            .action(("open", id), cx, Action::EditFile(file.clone()))
                            .tooltip(hint("Open it again", p)),
                    )
                    .child(
                        control(Icon::Folder, p)
                            .size(px(24.))
                            .action(
                                ("reveal", id),
                                cx,
                                Action::ShowInSystem(edit.copy.directory.path().to_owned()),
                            )
                            .tooltip(hint("Show your copy", p)),
                    )
                    .child(
                        control(Icon::Close, p)
                            .size(px(24.))
                            .action(("stop", id), cx, Action::StopEdit(id))
                            .tooltip(hint("Stop watching this file", p)),
                    )
            };
            rows = rows.child(
                kit::line(p)
                    .still()
                    .object(icon)
                    .name(file.name().to_owned())
                    .note(Some(state.into()))
                    .trail(about)
                    .into_row(),
            );
        }
        let say = match self.app.edits.len() {
            0 => "Nothing is open in your editor.".to_owned(),
            1 => "1 file is open in your editor.".to_owned(),
            n => format!("{n} files are open in your editor."),
        };
        let auto = self.app.preferences.auto_upload_edits;
        let option = kit::line(p)
            .check(tick(auto, false, p))
            .name("Upload remote files on save")
            .into_row()
            .tap("auto-upload-edits", cx, |d: &mut Self| {
                d.app.toggle_auto_upload()
            })
            .role(Role::CheckBox)
            .aria_label("Upload remote files on save")
            .aria_toggled(if auto { Toggled::True } else { Toggled::False });
        let note = if auto {
            "Future saves upload automatically. Changes already held here still need approval."
        } else {
            "Review changes before uploading them."
        };
        col()
            .gap(px(10.))
            .child(self.sentence(say, note))
            .child(rows)
            .child(
                row()
                    .gap(px(8.))
                    .child(div().flex_1().min_w_0().child(option))
                    .child(primary("Done", p).tap("done-edits", cx, Self::dismiss)),
            )
    }

    pub(super) fn transfer_details(&self, id: u64, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let Some((i, job)) = self.app.jobs.find(id) else {
            return col().child(self.sentence("That transfer is gone.", ""));
        };
        let name = job.task.to.name();
        let mut body = col().gap(px(10.));
        let mut actions = row().gap(px(6.)).flex_wrap().justify_end().flex_none();
        let finish = |item: Div, key: &'static str, action: Action| {
            item.tap(key, cx, move |d: &mut Self| {
                d.dismiss();
                d.apply(action.clone())
            })
        };
        let quiet = |text: &'static str| button(text, p).bg(p.pill).font_weight(STRONG);
        if let Status::Conflict(conflict) = &job.status {
            let incoming = &conflict.incoming;
            let existing = &conflict.existing;
            let folders = incoming.kind == Kind::Folder && existing.kind == Kind::Folder;
            let files = incoming.kind == Kind::File && existing.kind == Kind::File;
            let qualify = if folders {
                "Merging adds what is missing. Replacing also overwrites every file of the same name inside."
            } else if job.edit.is_some() {
                "It changed there while you were editing your copy."
            } else if job.task.root.is_some() {
                "It changed there after the folders were compared."
            } else if job.task.guard.is_some() {
                "It changed there again. Look at both before replacing."
            } else {
                "Nothing is overwritten until you choose."
            };
            body = body.child(self.sentence(format!("{name} already exists."), qualify));
            if let Some(site) = job
                .task
                .to
                .host()
                .and_then(|host| self.app.book.production_site(host))
            {
                body = body.child(
                    label(format!("{} is live", site.name))
                        .text_color(p.danger)
                        .font_weight(STRONG),
                );
            }
            body = body.child(self.place_line("In", &job.task.to.parent()));
            let mut versions = col();
            for (what, stamp) in [("Incoming", incoming), ("Existing", existing)] {
                let size = match stamp.kind {
                    Kind::File => format::bytes(stamp.size),
                    Kind::Folder => "Folder".into(),
                    _ => "Special file".into(),
                };
                versions = versions.child(
                    kit::line(p)
                        .still()
                        .object(explorer::view::object_for(
                            name,
                            stamp.kind,
                            job.task.to.host().is_none(),
                        ))
                        .name(what)
                        .note(Some(size.into()))
                        .cell(
                            format::date(stamp.modified),
                            explorer::view::Widths::default().get(explorer::view::Edge::Modified),
                            kit::Align::Start,
                        )
                        .into_row(),
                );
            }
            body = body.child(versions);
            let value = &self.view.prompt;
            let valid = value != name && job.task.to.parent().child(value).is_ok();
            body = body
                .child(
                    row()
                        .gap(px(10.))
                        .child(detail("New name if you keep both", p.ink_3).flex_none())
                        .when(!valid, |s| {
                            s.child(detail("needs a different name", p.danger))
                        }),
                )
                .child(
                    kit::field(p)
                        .bg(p.surface)
                        .border_color(p.accent)
                        .child(self.input.clone()),
                );
            actions = actions
                .child(finish(quiet("Skip"), "skip", Action::Cancel(i)))
                .child(div().flex_1());
            if folders || files {
                actions = actions.child(finish(
                    quiet("Replace"),
                    "replace",
                    Action::Resolve(i, engine::transfer::Policy::Replace, None),
                ));
            }
            if folders {
                actions = actions.child(finish(
                    quiet("Merge"),
                    "merge",
                    Action::Resolve(i, engine::transfer::Policy::SkipExisting, None),
                ));
            }
            actions = actions.child(
                primary("Keep both", p)
                    .when(!valid, |s| s.opacity(0.45))
                    .tap("keep-both", cx, Self::submit),
            );
        } else {
            let (say, qualify) = match &job.status {
                Status::Running => {
                    let pace = jobs::pace(job);
                    let checking = job.progress.checking.load(Relaxed);
                    (
                        format!("{name} is crossing."),
                        if checking > 0 {
                            format!("Checking what arrived, {} to go.", format::bytes(checking))
                        } else if pace.phase.is_some() {
                            "Finishing.".to_owned()
                        } else {
                            format!("{} so far, at {}.", pace.amount, pace.rate)
                        },
                    )
                }
                Status::Waiting => (format!("{name} is waiting its turn."), String::new()),
                Status::Paused => (
                    format!("{name} is paused."),
                    format!("{} went across before it stopped.", jobs::bytes_moved(job)),
                ),
                Status::Done => (
                    format!("{name} arrived."),
                    format!(
                        "{} in {}{}.",
                        format::bytes(job.transferred),
                        if job.elapsed_ms < 1500 {
                            format!("{} ms", job.elapsed_ms)
                        } else {
                            format!("{} seconds", job.elapsed_ms / 1000)
                        },
                        if job.verified > 0 {
                            ", read back and checked"
                        } else {
                            ""
                        }
                    ),
                ),
                Status::Canceled => (format!("{name} was stopped."), String::new()),
                Status::Failed(error) => (format!("{name} did not arrive."), error.clone()),
                Status::Conflict(_) => unreachable!("handled above"),
            };
            body = body.child(
                div()
                    .max_h(px(140.))
                    .id("job-status")
                    .overflow_y_scroll()
                    .child(self.sentence(say, qualify)),
            );
            let mut places = col();
            if job.edit.is_none() {
                places = places.child(self.place_line("From", &job.task.from.parent()));
            }
            body = body.child(places.child(self.place_line("To", &job.task.to.parent())));
            if let Some(digest) = job
                .sha256
                .clone()
                .filter(|_| matches!(job.status, Status::Done))
            {
                let short = match (
                    digest.get(..8),
                    digest.get(digest.len().saturating_sub(6)..),
                ) {
                    (Some(start), Some(end)) if digest.len() > 20 => format!("{start} … {end}"),
                    _ => digest.clone(),
                };
                body = body.child(
                    row()
                        .gap(px(10.))
                        .child(detail("SHA-256", p.ink_3).w(px(44.)).flex_none())
                        .child(label(short).flex_1())
                        .child(
                            control(Icon::Copy, p)
                                .size(px(24.))
                                .id("copy-hash")
                                .cursor_pointer()
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(digest.clone()))
                                }))
                                .tooltip(hint("Copy the whole of it", p)),
                        ),
                );
            }
            if job.retained() || matches!(job.status, Status::Failed(_)) {
                actions = actions.child(finish(quiet("Remove"), "cancel-job", Action::Cancel(i)));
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
                            quiet("Start over"),
                            "restart",
                            Action::Retry(i, true),
                        ))
                    }
                    actions = actions.child(finish(
                        primary(
                            if job.task.resume {
                                "Carry on"
                            } else {
                                "Try again"
                            },
                            p,
                        ),
                        "resume",
                        Action::Retry(i, false),
                    ))
                }
                Status::Done => {
                    actions =
                        actions.child(finish(primary("Show it", p), "visit", Action::Visit(i)))
                }
                _ => {
                    actions = actions.child(primary("Done", p).tap("done", cx, Self::dismiss));
                }
            }
        }
        body.child(actions.pt(px(4.)))
    }
}
