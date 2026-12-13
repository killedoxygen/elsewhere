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
        Dialog::Compare => ("Compare folders", "", ""),
        Dialog::Preview(..) => ("Preview", "", ""),
        Dialog::Edits => ("Editing remotely", "", ""),
        Dialog::Settings => ("Settings", "", ""),
        Dialog::Editor => ("Text editor", "Save", "System default"),
        Dialog::Pin => ("Save folder pair", "Save", "Pair name"),
        Dialog::Transfer(_) => ("Transfer details", "", ""),
        Dialog::GoTo(_) => ("Go to folder", "Open", "Path or ~/folder"),
        Dialog::NewFolder(_) => ("New folder", "Create", "Folder name"),
        Dialog::Rename(..) => ("Rename", "Rename", "New name"),
        Dialog::Delete(..) => ("Delete permanently?", "Delete", ""),
        Dialog::Connect => ("Where to?", "", ""),
        Dialog::Quit => ("Close Elsewhere?", "Close", ""),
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
    if matches!(dialog, Dialog::Compare) {
        super::compare::show(ctx, cx);
        return;
    }
    if let Dialog::Preview(side, index, ref file) = dialog {
        super::preview::show(ctx, cx, side, index, file);
        return;
    }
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
        let wide = (ctx.content_rect().width() - 64.).min(match dialog {
            Dialog::Connect => 460.,
            Dialog::Transfer(_) => 394.,
            Dialog::Settings => 280.,
            _ => 340.,
        });
        ui.set_width(wide);
        let (title, _) = ui.allocate_exact_size(vec2(wide, 22.), Sense::hover());
        let heading = match dialog {
            Dialog::Transfer(id) => super::details::heading(cx, id),
            _ => words.heading.to_owned(),
        };
        text::clipped(ui, title.with_max_x(title.right() - 30.), &heading, face::heading(), p.ink);
        if matches!(dialog, Dialog::Transfer(_) | Dialog::Settings | Dialog::Connect) {
            let x = rect(title.right() - 24., title.top() - 3., metric::CONTROL, metric::CONTROL);
            close = IconButton::new(Icon::Close, "Close").show(ui, x).clicked();
        }
        if matches!(dialog, Dialog::Settings) {
            ui.add_space(12.);
            super::settings::options(ui, cx);
            return;
        }
        if matches!(dialog, Dialog::Edits) {
            close = super::edits::show(ui, cx);
            return;
        }
        if matches!(dialog, Dialog::Editor) {
            ui.add_space(12.);
            sentence(ui, "Enter an application path or command. Leave blank for the default editor.");
        }
        if let Dialog::Transfer(id) = dialog {
            close |= super::details::show(ui, cx, id);
            return;
        }
        if matches!(dialog, Dialog::Connect) {
            ui.add_space(10.);
            let limit = (ctx.content_rect().height() - 160.).clamp(160., 360.);
            let (area, _) = ui.allocate_exact_size(vec2(wide, limit), Sense::hover());
            connect::in_dialog(ui, area, cx);
            return;
        }
        ui.add_space(10.);
        if matches!(dialog, Dialog::Pin) && let Some(p) = cx.app.pair() {
            sentence(ui, &format!("{}  ↔  {}", p.local.display(), p.label()));
            ui.add_space(12.);
        }
        match &dialog {
            Dialog::Delete(_, name, _) => {
                sentence(ui, &format!("Delete “{name}”? This can’t be undone."))
            }
            Dialog::Quit => {
                if cx.app.busy() {
                    sentence(ui, if cx.app.book.private {
                        "Activity history is off. Unfinished transfers will be canceled."
                    } else {
                        "Transfers will pause. Resume them from Transfers when you return."
                    });
                }
                if !cx.app.edits.is_empty() {
                    sentence(ui, "Editor uploads will stop. Unsynced copies stay in the local editing folder.");
                }
            }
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
        Dialog::Settings => (),
        Dialog::Editor => cx.emit(Action::SetEditor(value)),
        Dialog::Preview(..)
        | Dialog::Edits
        | Dialog::Compare
        | Dialog::Connect
        | Dialog::Transfer(_) => (),
        Dialog::Pin => cx.emit(Action::Pin(value)),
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
