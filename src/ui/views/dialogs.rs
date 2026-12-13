//! Questions the window asks, one at a time. Each is a sheet with a footer.
use super::{compare, connect, details, edits, preview, settings};
use crate::{
    files::Edit,
    ui::{
        actions::{Action, Cx},
        model::paths,
        state::Dialog,
        theme::face,
        widgets::{
            button::Tone,
            dialog::{self, Footer, Sheet},
            field::Field,
            stop::{self, Stop},
        },
    },
};
use eframe::egui::*;

/// What a simple prompt says: its title, its answer, and the hint in its field.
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
        Dialog::Quit => ("Close Elsewhere?", "Close", ""),
        Dialog::Editor => ("Text editor", "Save", "System default"),
        Dialog::Pin => ("Save folder pair", "Save", "Pair name"),
        // These draw themselves.
        Dialog::Connect
        | Dialog::Compare
        | Dialog::Preview(..)
        | Dialog::Edits
        | Dialog::Settings
        | Dialog::Transfer(_) => ("", "", ""),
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
    match &dialog {
        Dialog::Compare => return compare::show(ctx, cx),
        Dialog::Preview(side, index, file) => return preview::show(ctx, cx, *side, *index, file),
        Dialog::Edits => return edits::show(ctx, cx),
        Dialog::Transfer(id) => return details::show(ctx, cx, *id),
        Dialog::Connect => return choose_host(ctx, cx),
        Dialog::Settings => return all_settings(ctx, cx),
        _ => (),
    }
    let words = words(&dialog);
    let mut accept = false;
    let mut close = false;
    let dismissed = Sheet::new("prompt", words.heading).show(ctx, |ui| {
        ui.add_space(10.);
        let mut field = true;
        match &dialog {
            Dialog::Delete(_, name, _) => {
                dialog::sentence(ui, &format!("Delete “{name}”? This can’t be undone."));
                field = false;
            }
            Dialog::Quit => {
                // Say only what closing will actually interrupt.
                if cx.app.busy() {
                    dialog::sentence(
                        ui,
                        if cx.app.book.private {
                            "Activity history is off, so unfinished transfers will be canceled."
                        } else {
                            "Transfers will pause. Resume them from Transfers when you come back."
                        },
                    );
                }
                if !cx.app.edits.is_empty() {
                    dialog::sentence(
                        ui,
                        "Editor uploads will stop. Copies that were not uploaded stay in the local editing folder.",
                    );
                }
                field = false;
            }
            Dialog::Editor => {
                dialog::sentence(
                    ui,
                    "An application path or a command. Leave it empty for the default editor.",
                );
                ui.add_space(12.);
            }
            Dialog::Pin => {
                // Which two folders the name will stand for.
                if let Some(pair) = cx.app.pair() {
                    let (here, there) = paths::of_pair(cx.app, &pair);
                    for place in [here, there] {
                        stop::show(
                            ui,
                            &Stop {
                                host: place.host.as_deref(),
                                path: &place.path,
                            },
                            false,
                        );
                    }
                    ui.add_space(10.);
                }
            }
            _ => (),
        }
        if field {
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::hover());
            let focus = std::mem::take(&mut cx.view.focus_prompt);
            accept |= Field::new(&mut cx.view.prompt, words.hint, face::body())
                .focus(focus)
                .salt(words.heading)
                .show(ui, area)
                .submitted;
        }
        let mut footer = Footer::new(ui);
        let tone = if matches!(dialog, Dialog::Delete(..) | Dialog::Quit) {
            Tone::Danger
        } else {
            Tone::Primary
        };
        accept |= footer.action(ui, words.submit, tone);
        let stay = if matches!(dialog, Dialog::Quit) {
            "Keep going"
        } else {
            "Cancel"
        };
        close = footer.action(ui, stay, Tone::Quiet);
    });
    if dismissed || close {
        cx.view.dialog = None;
        return;
    }
    if accept {
        submit(dialog, cx);
    }
}

/// Every setting in one sheet, for windows with no sidebar to hang a menu on.
fn all_settings(ctx: &Context, cx: &mut Cx) {
    let dismissed = Sheet::new("settings", "Settings")
        .width(280.)
        .close_button()
        .show(ctx, |ui| {
            ui.add_space(10.);
            settings::options(ui, cx);
        });
    if dismissed {
        cx.view.dialog = None;
    }
}

/// "Where to?" as a sheet, for changing host while connected.
fn choose_host(ctx: &Context, cx: &mut Cx) {
    let dismissed = Sheet::new("where", "Where to?")
        .width(460.)
        .close_button()
        .show(ctx, |ui| {
            ui.add_space(10.);
            let limit = (ctx.content_rect().height() - 160.).clamp(160., 360.);
            let (area, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), limit), Sense::hover());
            connect::in_dialog(ui, area, cx);
        });
    if dismissed {
        cx.view.dialog = None;
    }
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
        Dialog::Editor => cx.emit(Action::SetEditor(value)),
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
        Dialog::Preview(..)
        | Dialog::Edits
        | Dialog::Compare
        | Dialog::Connect
        | Dialog::Settings
        | Dialog::Transfer(_) => (),
    }
}
