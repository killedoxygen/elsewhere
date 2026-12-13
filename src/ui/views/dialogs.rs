//! Questions the window asks, one at a time, on a lifted surface.
use super::connect;
use crate::{
    files::Edit,
    ui::{
        actions::{Action, Cx},
        icons::Icon,
        state::Dialog,
        theme::{Palette, face, metric},
        widgets::{
            button::{self, IconButton, Tone},
            field::Field,
            rect, text,
        },
    },
};
use eframe::egui::*;

struct Words {
    heading: &'static str,
    submit: &'static str,
    hint: &'static str,
}

fn words(dialog: &Dialog) -> Words {
    let (heading, submit, hint) = match dialog {
        Dialog::GoTo(_) => ("Go to folder", "Open", "Path or ~/folder"),
        Dialog::NewFolder(_) => ("New folder", "Create", "Folder name"),
        Dialog::Rename(..) => ("Rename", "Rename", "New name"),
        Dialog::Delete(..) => ("Delete permanently?", "Delete", ""),
        Dialog::Connect => ("Where to?", "", ""),
        Dialog::Quit => ("Transfers in progress", "Cancel transfers", ""),
    };
    Words {
        heading,
        submit,
        hint,
    }
}

pub fn show(ctx: &Context, cx: &mut Cx) {
    let Some(dialog) = cx.view.dialog.clone() else {
        return;
    };
    let words = words(&dialog);
    let mut accept = false;
    let mut close = false;
    let modal = Modal::new(Id::unique("dialog"))
        .frame(
            Frame::window(ctx.global_style().as_ref())
                .inner_margin(16)
                .corner_radius(12),
        )
        .backdrop_color(Color32::from_black_alpha(72));
    let response = modal.show(ctx, |ui| {
        let p = Palette::get(ui);
        ui.spacing_mut().item_spacing.y = 0.;
        let wide = (ctx.content_rect().width() - 64.).min(if matches!(dialog, Dialog::Connect) {
            460.
        } else {
            340.
        });
        ui.set_width(wide);
        let (title, _) = ui.allocate_exact_size(vec2(wide, 22.), Sense::hover());
        text::label(
            ui,
            title.left_center(),
            Align2::LEFT_CENTER,
            words.heading,
            face::heading(),
            p.ink,
        );
        if matches!(dialog, Dialog::Connect) {
            let x = rect(
                title.right() - 24.,
                title.top() - 3.,
                metric::CONTROL,
                metric::CONTROL,
            );
            close = IconButton::new(Icon::Close, "Close").show(ui, x).clicked();
            ui.add_space(10.);
            let limit = (ctx.content_rect().height() - 160.).clamp(160., 360.);
            let (area, _) = ui.allocate_exact_size(vec2(wide, limit), Sense::hover());
            connect::in_dialog(ui, area, cx);
            return;
        }
        ui.add_space(10.);
        match &dialog {
            Dialog::Delete(_, name, _) => {
                sentence(ui, &format!("Delete “{name}”? This can’t be undone."))
            }
            Dialog::Quit => sentence(
                ui,
                "Close Elsewhere? Files already copied will stay in place.",
            ),
            _ => {
                let (area, _) = ui.allocate_exact_size(vec2(wide, 30.), Sense::hover());
                let focus = std::mem::take(&mut cx.view.focus_prompt);
                let out = Field::new(&mut cx.view.prompt, words.hint, face::body())
                    .focus(focus)
                    .salt(words.heading)
                    .show(ui, area);
                accept |= out.submitted;
            }
        }
        ui.add_space(16.);
        let (bar, _) = ui.allocate_exact_size(vec2(wide, metric::ROW), Sense::hover());
        let submit = button::button_width(ui, words.submit).max(76.);
        let tone = if matches!(dialog, Dialog::Delete(..) | Dialog::Quit) {
            Tone::Danger
        } else {
            Tone::Primary
        };
        accept |= button::button(
            ui,
            rect(bar.right() - submit, bar.top(), submit, metric::ROW),
            words.submit,
            tone,
        )
        .clicked();
        let cancel = if matches!(dialog, Dialog::Quit) {
            "Keep going"
        } else {
            "Cancel"
        };
        let cancel_width = button::button_width(ui, cancel).max(76.);
        close |= button::button(
            ui,
            rect(
                bar.right() - submit - 8. - cancel_width,
                bar.top(),
                cancel_width,
                metric::ROW,
            ),
            cancel,
            Tone::Quiet,
        )
        .clicked();
    });
    if response.should_close() || close {
        cx.view.dialog = None;
        return;
    }
    if accept {
        submit(dialog, cx);
    }
}

fn sentence(ui: &mut Ui, words: &str) {
    let p = Palette::get(ui);
    let width = ui.available_width();
    let at = ui.cursor().min;
    let height = text::paragraph(ui, at, width, words, face::regular(12.5), p.ink_2);
    ui.allocate_exact_size(vec2(width, height), Sense::hover());
}

fn submit(dialog: Dialog, cx: &mut Cx) {
    let value = cx.view.prompt.clone();
    if let Dialog::NewFolder(side) | Dialog::Rename(side, _) = &dialog
        && let Err(err) = cx.app.pane(*side).path.validate_child(&value)
    {
        // Leave the dialog open so the name can be fixed.
        cx.emit(Action::Notice(err.to_string()));
        return;
    }
    cx.view.dialog = None;
    match dialog {
        Dialog::Connect => (),
        Dialog::GoTo(side) => {
            let pane = cx.app.pane(side);
            cx.emit(Action::Navigate(
                side,
                pane.path.resolve(&value, &pane.home),
            ));
        }
        Dialog::NewFolder(side) => cx.emit(Action::Edit(side, Edit::NewFolder(value))),
        Dialog::Rename(side, old) => {
            if value != old {
                cx.emit(Action::Edit(side, Edit::Rename(old, value)));
            }
        }
        Dialog::Delete(side, name, kind) => cx.emit(Action::Edit(side, Edit::Delete(name, kind))),
        Dialog::Quit => cx.emit(Action::Quit),
    }
}
