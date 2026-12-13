use crate::ui::{
    actions::{Action, Cx},
    theme::{Palette, face},
    widgets::{button::Tone, menu, text},
};
use eframe::egui::*;

pub fn show(ui: &mut Ui, cx: &mut Cx) -> bool {
    let p = Palette::get(ui);
    ui.add_space(12.);
    ui.label(
        RichText::new("While Elsewhere is open, saving in your editor updates the remote file.")
            .color(p.ink_2),
    );
    ui.add_space(10.);
    ScrollArea::vertical().max_height(240.).show(ui, |ui| {
        for (&id, edit) in &cx.app.edits {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::hover());
            text::clipped(
                ui,
                r,
                &edit.copy.original.label(),
                face::body_strong(),
                p.ink,
            );
            let status = if edit.uploading.is_some() {
                "Check Transfers"
            } else if edit.pending.is_some() {
                "Waiting to reconnect"
            } else if edit.unsynced {
                "Local changes only"
            } else {
                "Saved"
            };
            ui.label(RichText::new(status).color(p.ink_3));
            ui.horizontal(|ui| {
                if ui.button("Open copy").clicked() {
                    cx.emit(Action::EditFile(edit.copy.original.clone()));
                }
                if ui.button("Show in folder").clicked() {
                    cx.emit(Action::Reveal(edit.copy.directory.path().to_owned()));
                }
                if ui.button("Stop editing").clicked() {
                    cx.emit(Action::StopEdit(id));
                }
            });
            menu::gap(ui);
        }
    });
    super::details::choice(ui, "Close", Tone::Quiet)
}
