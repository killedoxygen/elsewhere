//! One transfer, looked at closely: what stopped it and what can be done about it.
use crate::{
    app::{Job, Status},
    files::Kind,
    transfer::{Policy, Stamp},
    ui::{
        actions::{Action, Cx},
        format,
        icons::{self, Icon},
        model::paths,
        theme::{Palette, face, metric},
        widgets::{
            button::Tone,
            dialog::{self, Footer, Sheet},
            field::Field,
            row,
            stop::{self, Stop},
            text,
        },
    },
};
use eframe::egui::*;

/// A name for keeping an incoming file beside the one already there.
pub fn copy_name(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => format!("{stem} copy.{extension}"),
        _ => format!("{name} copy"),
    }
}

pub fn show(ctx: &Context, cx: &mut Cx, id: u64) {
    let found = cx
        .app
        .jobs
        .iter()
        .enumerate()
        .find(|(_, job)| job.task.id == id);
    let Some((index, job)) = found else {
        cx.view.dialog = None;
        return;
    };
    if matches!(job.status, Status::Done) {
        cx.view.dialog = None;
        return;
    }
    let name = job.task.to.name().to_owned();
    let target = job.task.to.host().unwrap_or("this computer");
    let title = match &job.status {
        Status::Conflict(_) if job.edit.is_some() || job.task.guard.is_some() => {
            format!("“{name}” changed on {target}")
        }
        Status::Conflict(_) => format!("“{name}” is already on {target}"),
        _ => name.clone(),
    };
    let mut done = false;
    let dismissed = Sheet::new("transfer", &title).width(440.).show(ctx, |ui| {
        ui.add_space(8.);
        done = match &job.status {
            Status::Conflict(conflict) => {
                collision(ui, cx, index, job, &conflict.incoming, &conflict.existing)
            }
            _ => progress(ui, cx, index, job),
        };
    });
    if done || dismissed {
        cx.view.dialog = None;
    }
}

/// Where a job is copying to, said the short way.
fn destination(ui: &mut Ui, cx: &Cx, job: &Job) {
    let place = paths::of(cx.app, &job.task.to.parent());
    stop::show(
        ui,
        &Stop {
            host: place.host.as_deref(),
            path: &place.path,
        },
        false,
    );
}

/// The two things that want the same name, side by side.
fn stamp(ui: &mut Ui, label: &str, name: &str, stamp: &Stamp) {
    let p = Palette::get(ui);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), metric::ROW), Sense::hover());
    icons::paint_object(
        ui,
        area.left_center() + vec2(10., 0.),
        Icon::for_entry(name, stamp.kind),
        1.,
    );
    text::label(
        ui,
        area.left_center() + vec2(28., 0.),
        Align2::LEFT_CENTER,
        label,
        face::body(),
        p.ink,
    );
    text::label(
        ui,
        area.right_center() - vec2(112., 0.),
        Align2::RIGHT_CENTER,
        &match stamp.kind {
            Kind::File => format::bytes(stamp.size),
            Kind::Folder => "Folder".to_owned(),
            _ => "Special file".to_owned(),
        },
        face::detail(),
        p.ink_3,
    );
    text::label(
        ui,
        area.right_center() - vec2(100., 0.),
        Align2::LEFT_CENTER,
        &format::date(stamp.modified),
        face::detail(),
        p.ink_3,
    );
}

fn collision(
    ui: &mut Ui,
    cx: &mut Cx,
    index: usize,
    job: &Job,
    incoming: &Stamp,
    existing: &Stamp,
) -> bool {
    let name = job.task.to.name();
    let folders = incoming.kind == Kind::Folder && existing.kind == Kind::Folder;
    let files = incoming.kind == Kind::File && existing.kind == Kind::File;
    destination(ui, cx, job);
    ui.add_space(6.);
    stamp(ui, "Incoming", name, incoming);
    stamp(ui, "Existing", name, existing);
    let why = if folders {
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
    if !why.is_empty() {
        ui.add_space(8.);
        dialog::sentence(ui, why);
    }
    ui.add_space(12.);
    // A second name must be a real, different one before it can be used.
    let (title, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::hover());
    row::caption(ui, title.translate(vec2(-8., 4.)), "Keep both as");
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::hover());
    // The second name is the safe answer, so it has the keyboard: Return keeps both.
    let focus = std::mem::take(&mut cx.view.focus_prompt);
    let field = Field::new(&mut cx.view.prompt, "New name", face::body())
        .focus(focus)
        .salt("keep both")
        .show(ui, area);

    let unusable = job.task.to.name() == cx.view.prompt
        || job.task.to.parent().child(&cx.view.prompt).is_err();
    if unusable {
        text::label(
            ui,
            title.right_bottom() + vec2(0., -3.),
            Align2::RIGHT_BOTTOM,
            "Choose a different name",
            face::caption(),
            Palette::get(ui).danger,
        );
    }
    let mut footer = Footer::new(ui);
    let mut answer = None;
    let keep = if folders { Tone::Quiet } else { Tone::Primary };
    if folders && footer.action(ui, "Merge", Tone::Primary) {
        answer = Some(Action::Resolve(index, Policy::SkipExisting, None));
    }
    if (footer.action(ui, "Keep both", keep) || field.submitted) && !unusable {
        answer = Some(Action::Resolve(
            index,
            Policy::Ask,
            Some(cx.view.prompt.clone()),
        ));
    }
    if (folders || files)
        && footer.action(
            ui,
            if folders && ui.available_width() >= 402. {
                "Merge and replace"
            } else {
                "Replace"
            },
            Tone::Danger,
        )
    {
        answer = Some(Action::Resolve(index, Policy::Replace, None));
    }
    if footer.aside(ui, "Skip") {
        answer = Some(Action::Cancel(index));
    }
    match answer {
        Some(action) => {
            cx.emit(action);
            true
        }
        None => false,
    }
}

fn progress(ui: &mut Ui, cx: &mut Cx, index: usize, job: &Job) -> bool {
    let p = Palette::get(ui);
    // An editor upload comes from a working copy nobody needs to see.
    if job.edit.is_none() {
        let from = paths::of(cx.app, &job.task.from.parent());
        stop::show(
            ui,
            &Stop {
                host: from.host.as_deref(),
                path: &from.path,
            },
            false,
        );
    }
    destination(ui, cx, job);
    let words = match &job.status {
        Status::Failed(error) => Some((error.clone(), p.danger)),
        Status::Paused => Some((
            "Paused. What was copied so far is kept.".to_owned(),
            p.ink_2,
        )),
        Status::Canceled => Some(("Canceled.".to_owned(), p.ink_2)),
        Status::Waiting => Some(("Waiting for its turn.".to_owned(), p.ink_2)),
        _ => None,
    };
    if let Some((words, ink)) = words {
        ui.add_space(8.);
        dialog::sentence_in(ui, &words, ink);
    }
    let mut footer = Footer::new(ui);
    let mut answer = None;
    let mut close = false;
    match &job.status {
        Status::Waiting | Status::Running => {
            if footer.action(ui, "Pause", Tone::Primary) {
                answer = Some(Action::Pause(index));
            }
            close = footer.action(ui, "Close", Tone::Quiet);
        }
        _ => {
            let again = if job.task.resume {
                "Resume"
            } else {
                "Try again"
            };
            if footer.action(ui, again, Tone::Primary) {
                answer = Some(Action::Retry(index, false));
            }
            if job.task.resume && footer.action(ui, "Start over", Tone::Quiet) {
                answer = Some(Action::Retry(index, true));
            }
            if !job.retained() && !matches!(job.status, Status::Failed(_)) {
                close = footer.action(ui, "Close", Tone::Quiet);
            }
        }
    }
    let cancellable = job.retained() || matches!(job.status, Status::Failed(_));
    if cancellable && footer.aside(ui, "Cancel transfer") {
        answer = Some(Action::Cancel(index));
    }
    if let Some(action) = answer {
        cx.emit(action);
        return true;
    }
    close
}
