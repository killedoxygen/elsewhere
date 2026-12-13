//! Review one transfer. The proposed second name is always the safe default.
use crate::{
    app::{Job, Status},
    files::Kind,
    transfer::{Conflict, Policy},
    ui::{
        actions::{Action, Cx},
        format,
        theme::{Palette, face},
        widgets::{
            button::{self, Tone},
            field::Field,
            rect, text,
        },
    },
};
use eframe::egui::*;

pub fn copy_name(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} copy.{ext}"),
        _ => format!("{name} copy"),
    }
}

pub fn heading(cx: &Cx, id: u64) -> String {
    cx.app
        .jobs
        .iter()
        .find(|job| job.task.id == id)
        .map_or_else(|| "Transfer".into(), |job| job.task.to.name().to_owned())
}

pub(super) fn choice(ui: &mut Ui, title: &str, tone: Tone) -> bool {
    ui.add_space(5.);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::hover());
    button::button(ui, area, title, tone).clicked()
}

fn location(ui: &mut Ui, value: &str) {
    let (line, hover) = ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::hover());
    text::clipped(ui, line, value, face::body(), Palette::get(ui).ink_2);
    hover.on_hover_text(value);
}

pub fn show(ui: &mut Ui, cx: &mut Cx, id: u64) -> bool {
    let Some((i, job)) = cx
        .app
        .jobs
        .iter()
        .enumerate()
        .find(|(_, j)| j.task.id == id)
    else {
        return true;
    };
    ui.add_space(10.);
    if let Status::Conflict(info) = &job.status {
        return review(ui, cx, i, job, info);
    }
    if job.edit.is_none() {
        location(ui, &format!("From  {}", job.task.from.parent().label()));
    }
    location(ui, &format!("To  {}", job.task.to.parent().label()));
    ui.add_space(10.);
    let mut action = None;
    match &job.status {
        Status::Waiting | Status::Running => {
            if choice(ui, "Pause transfer", Tone::Primary) {
                action = Some(Action::Pause(i));
            }
        }
        Status::Paused | Status::Failed(_) | Status::Canceled => {
            if let Status::Failed(error) = &job.status {
                ui.label(RichText::new(error).color(Palette::get(ui).danger));
            }
            if choice(
                ui,
                if job.task.resume {
                    "Resume transfer"
                } else {
                    "Try again"
                },
                Tone::Primary,
            ) {
                action = Some(Action::Retry(i, false));
            }
            if job.task.resume && choice(ui, "Restart from the beginning", Tone::Quiet) {
                action = Some(Action::Retry(i, true));
            }
        }
        _ => return true,
    }
    if (job.retained() || matches!(job.status, Status::Failed(_)))
        && choice(ui, "Cancel transfer", Tone::Quiet)
    {
        action = Some(Action::Cancel(i));
    }
    if let Some(action) = action {
        cx.emit(action);
        return true;
    }
    false
}

fn review(ui: &mut Ui, cx: &mut Cx, i: usize, job: &Job, info: &Conflict) -> bool {
    let p = Palette::get(ui);
    let folders = info.incoming.kind == Kind::Folder && info.existing.kind == Kind::Folder;
    let files = info.incoming.kind == Kind::File && info.existing.kind == Kind::File;
    let target = job.task.to.host().unwrap_or("this computer");
    if folders {
        ui.label("Merge to add missing files, or keep a separate copy. Replacing will overwrite matching files in every subfolder.");
    } else {
        let message = if job.edit.is_some() {
            format!("The file on {target} changed while you were editing.")
        } else if job.task.guard.is_some() {
            format!("The file on {target} changed since your review.")
        } else {
            format!("This name is already in use on {target}.")
        };
        ui.label(RichText::new(message).font(face::body()));
        ui.add_space(8.);
        for (title, stamp) in [("Incoming", &info.incoming), ("Existing", &info.existing)] {
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::hover());
            text::label(
                ui,
                line.left_center(),
                Align2::LEFT_CENTER,
                title,
                face::body_strong(),
                p.ink,
            );
            let size = match stamp.kind {
                Kind::File => format::bytes(stamp.size),
                Kind::Folder => "Folder".into(),
                _ => "Special file".into(),
            };
            text::label(
                ui,
                line.right_center(),
                Align2::RIGHT_CENTER,
                &format!("{}     {}", size, format::date(stamp.modified)),
                face::caption(),
                p.ink_2,
            );
        }
    }
    ui.add_space(12.);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::hover());
    let field = Field::new(&mut cx.view.prompt, "New name", face::body())
        .salt("conflict")
        .show(ui, area.with_max_x(area.right() - 106.));
    let keep = button::button(
        ui,
        rect(area.right() - 98., area.top(), 98., 30.),
        "Keep both",
        Tone::Primary,
    );
    let invalid = job.task.to.name() == cx.view.prompt
        || job.task.to.parent().child(&cx.view.prompt).is_err();
    if invalid {
        ui.label(RichText::new("Choose a different, valid name.").color(p.danger));
    } else if field.submitted || keep.clicked() {
        cx.emit(Action::Resolve(
            i,
            Policy::Ask,
            Some(cx.view.prompt.clone()),
        ));
        return true;
    }
    ui.add_space(14.);
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::hover());
    if button::button(
        ui,
        rect(bar.left(), bar.top(), 60., 28.),
        "Skip",
        Tone::Quiet,
    )
    .clicked()
    {
        cx.emit(Action::Cancel(i));
        return true;
    }
    if folders
        && button::button(
            ui,
            rect(bar.right() - 186., bar.top(), 78., 28.),
            "Merge",
            Tone::Quiet,
        )
        .on_hover_text("Skip files that already exist")
        .clicked()
    {
        cx.emit(Action::Resolve(i, Policy::SkipExisting, None));
        return true;
    }
    if (folders || files)
        && button::button(
            ui,
            rect(bar.right() - 98., bar.top(), 98., 28.),
            "Replace",
            Tone::Danger,
        )
        .clicked()
    {
        cx.emit(Action::Resolve(i, Policy::Replace, None));
        return true;
    }
    false
}
