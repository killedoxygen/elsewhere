//! Remote files open in an editor on this computer, and what each save is doing.
use crate::ui::{
    actions::{Action, Cx},
    icons::{self, Icon},
    model::paths,
    theme::{Palette, face, metric},
    widgets::{
        button::{IconButton, Tone},
        dialog::{self, Footer, Sheet},
        rect, text,
    },
};
use eframe::egui::*;

pub fn show(ctx: &Context, cx: &mut Cx) {
    let mut close = false;
    let dismissed = Sheet::new("edits", "Editing remotely")
        .width(460.)
        .show(ctx, |ui| {
            let p = Palette::get(ui);
            ui.add_space(8.);
            dialog::sentence(
                ui,
                "While Elsewhere is open, saving in your editor updates the remote file.",
            );
            ui.add_space(10.);
            ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                for (&id, edit) in &cx.app.edits {
                    ui.push_id(id, |ui| {
                        let (area, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), metric::ROW),
                            Sense::hover(),
                        );
                        let file = &edit.copy.original;
                        icons::paint_object(
                            ui,
                            area.left_center() + vec2(10., 0.),
                            Icon::for_entry(file.name(), crate::files::Kind::File),
                            1.,
                        );
                        let slot = |n: f32| {
                            rect(
                                area.right() - n * metric::CONTROL,
                                area.top(),
                                metric::CONTROL,
                                metric::CONTROL,
                            )
                        };
                        if IconButton::new(Icon::Close, "Stop editing")
                            .show(ui, slot(1.))
                            .clicked()
                        {
                            cx.emit(Action::StopEdit(id));
                        }
                        if IconButton::new(Icon::Folder, "Show the working copy")
                            .show(ui, slot(2.))
                            .clicked()
                        {
                            cx.emit(Action::Reveal(edit.copy.directory.path().to_owned()));
                        }
                        if IconButton::new(Icon::Open, "Open in the editor")
                            .show(ui, slot(3.))
                            .clicked()
                        {
                            cx.emit(Action::EditFile(file.clone()));
                        }
                        let status = if let Some(task) = edit.uploading {
                            match cx
                                .app
                                .jobs
                                .iter()
                                .find(|job| job.task.id == task)
                                .map(|job| &job.status)
                            {
                                Some(crate::app::Status::Running) => "Uploading",
                                Some(crate::app::Status::Paused) => "Paused",
                                Some(crate::app::Status::Waiting) => "Waiting",
                                _ => "Check Transfers",
                            }
                        } else if edit.pending.is_some() {
                            "Waiting to reconnect"
                        } else if edit.unsynced {
                            "Local changes only"
                        } else {
                            "Saved"
                        };
                        let state = text::label(
                            ui,
                            pos2(slot(3.).left() - 10., area.center().y),
                            Align2::RIGHT_CENTER,
                            status,
                            face::detail(),
                            if edit.pending.is_some() {
                                p.accent
                            } else {
                                p.ink_3
                            },
                        );
                        let place = paths::of(cx.app, &file.parent());
                        let folder = place.host.map_or_else(
                            || place.path.clone(),
                            |host| format!("{host}  {}", place.path),
                        );
                        let room = area
                            .with_min_x(area.left() + 28.)
                            .with_max_x(state.left() - 12.);
                        let width = text::measure(ui, file.name(), face::body()).min(room.width());
                        text::clipped(ui, room, file.name(), face::body(), p.ink);
                        if room.width() > width + 64. {
                            text::clipped_head(
                                ui,
                                room.with_min_x(room.left() + width + 10.),
                                &folder,
                                face::detail(),
                                p.ink_3,
                            );
                        }
                        ui.interact(room, ui.make_persistent_id("edit"), Sense::hover())
                            .on_hover_text(file.label());
                    });
                }
            });
            close = Footer::new(ui).action(ui, "Done", Tone::Primary);
        });
    if close || dismissed {
        cx.view.dialog = None;
    }
}
