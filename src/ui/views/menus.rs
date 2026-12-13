//! What each menu offers. Every menu is built from the same rows.
use crate::{
    files::{Kind, Location},
    pane::{Nav, Side},
    ui::{
        actions::{Action, Cx},
        icons::Icon,
        state::Dialog,
        widgets::menu::{self, Item},
    },
};
use eframe::egui::*;

const WIDTH: f32 = 264.;

/// A shortcut written the way this platform writes it.
fn keys(ui: &Ui, modifiers: Modifiers, key: Key) -> String {
    ui.ctx()
        .format_shortcut(&KeyboardShortcut::new(modifiers, key))
}

/// On one file or folder.
pub fn row(ui: &mut Ui, side: Side, index: usize, cx: &mut Cx) {
    let pane = cx.app.pane(side);
    if index >= pane.visible.len() {
        return;
    }
    let single = pane.selected.len() == 1;
    let entry = pane.at(index);
    let can_open = side == Side::Local || matches!(entry.kind, Kind::Folder | Kind::Link);
    menu::begin(ui, WIDTH);
    let (icon, label) = if side == Side::Local {
        (Icon::ArrowRight, format!("Upload to {}", cx.app.target))
    } else {
        (Icon::ArrowLeft, "Download".to_owned())
    };
    if Item::new(icon, &label)
        .kind(menu::Kind::Send)
        .hint(&keys(ui, Modifiers::COMMAND, Key::Enter))
        .show(ui)
        .clicked()
    {
        cx.emit(Action::Send(side));
        ui.close();
    }
    menu::gap(ui);
    if menu::item(
        ui,
        Icon::Copy,
        "Copy",
        &keys(ui, Modifiers::COMMAND, Key::C),
    ) {
        cx.emit(Action::Copy(side, false));
        ui.close();
    }
    if side == Side::Remote {
        if menu::item(ui, Icon::Copy, "Copy for file manager", "") {
            cx.emit(Action::Copy(side, true));
            ui.close();
        }
        for host in cx.app.pool.keys().filter(|h| **h != cx.app.target) {
            if let Some(place) = cx.app.visited.get(host)
                && menu::Item::new(Icon::Host, &format!("Copy to {host}"))
                    .show(ui)
                    .on_hover_text(place.label())
                    .clicked()
            {
                cx.emit(Action::SendTo(
                    side,
                    crate::transfer::Node::Remote(host.clone(), place.remote.clone()),
                ));
                ui.close();
            }
        }
    }
    if !single {
        return;
    }
    menu::gap(ui);
    if entry.kind == Kind::File {
        if menu::item(ui, Icon::Eye, "Quick preview", "Space") {
            cx.emit(Action::Preview(side, index));
            ui.close();
        }
        if menu::item(
            ui,
            Icon::Rename,
            "Edit…",
            &keys(ui, Modifiers::COMMAND, Key::E),
        ) && let Ok(node) = cx.app.node(side).child(&entry.name)
        {
            cx.emit(Action::EditFile(node));
            ui.close();
        }
    }
    if can_open
        && menu::item(
            ui,
            Icon::Open,
            "Open",
            &keys(ui, Modifiers::NONE, Key::Enter),
        )
    {
        cx.emit(Action::Open(side, index));
        ui.close();
    }
    menu::gap(ui);
    if menu::item(ui, Icon::Rename, "Rename…", "F2") {
        cx.view
            .ask(Dialog::Rename(side, entry.name.clone()), entry.name.clone());
        ui.close();
    }
    if menu::item(ui, Icon::Copy, "Copy path", "") {
        ui.ctx().copy_text(pane.path.child(&entry.name).label());
        ui.close();
    }
    menu::gap(ui);
    if Item::new(Icon::Trash, "Delete…")
        .kind(menu::Kind::Danger)
        .hint("Del")
        .show(ui)
        .clicked()
    {
        cx.view.ask(
            Dialog::Delete(side, entry.name.clone(), entry.kind),
            String::new(),
        );
        ui.close();
    }
}

/// On the folder a pane is showing. Also the menu behind the three dots.
pub fn folder(ui: &mut Ui, side: Side, cx: &mut Cx) {
    let pane = cx.app.pane(side);
    menu::begin(ui, WIDTH);
    let command = Modifiers::COMMAND;
    if menu::item(
        ui,
        Icon::NewFolder,
        "New folder…",
        &keys(ui, command | Modifiers::SHIFT, Key::N),
    ) {
        cx.view.ask(Dialog::NewFolder(side), String::new());
        ui.close();
    }
    if menu::item(ui, Icon::Clipboard, "Paste", &keys(ui, command, Key::V)) {
        cx.emit(Action::Paste(side));
        ui.close();
    }
    if pane.path.parent().is_some()
        && menu::item(
            ui,
            Icon::Up,
            "Parent folder",
            &keys(ui, Modifiers::ALT, Key::ArrowUp),
        )
    {
        cx.emit(Action::History(side, Nav::Go));
        ui.close();
    }
    if menu::item(ui, Icon::GoTo, "Go to folder…", &keys(ui, command, Key::L)) {
        cx.view.ask(Dialog::GoTo(side), pane.path.label());
        ui.close();
    }
    if menu::item(ui, Icon::Refresh, "Refresh", &keys(ui, command, Key::R)) {
        cx.emit(Action::Refresh(side));
        ui.close();
    }
    menu::gap(ui);
    if menu::item(ui, Icon::Copy, "Copy folder path", "") {
        ui.ctx().copy_text(pane.path.label());
        ui.close();
    }
    if let Location::Local(path) = &pane.path
        && menu::item(ui, Icon::Open, "Show in file manager", "")
    {
        cx.emit(Action::Reveal(path.clone()));
        ui.close();
    }
    menu::gap(ui);
    if let Some(pair) = cx.app.pair() {
        if menu::item(
            ui,
            Icon::Swap,
            "Compare folders…",
            &keys(ui, command | Modifiers::SHIFT, Key::S),
        ) {
            cx.emit(Action::Compare(side));
            ui.close();
        }
        if let Some(saved) = cx.app.book.pairs.iter().find(|p| p.same(&pair)) {
            if menu::item(ui, Icon::Bookmark, "Remove folder pair", "") {
                cx.emit(Action::Forget(saved.clone()));
                ui.close();
            }
        } else if menu::item(
            ui,
            Icon::Bookmark,
            "Save folder pair…",
            &keys(ui, command, Key::D),
        ) {
            cx.view.ask(Dialog::Pin, pair.name);
            ui.close();
        }
        if Item::new(Icon::Transfers, "Linked browsing")
            .checked(cx.app.linked.is_some())
            .show(ui)
            .clicked()
        {
            cx.emit(Action::ToggleLink);
            ui.close();
        }
        menu::gap(ui);
    }
    super::settings::hidden(ui, cx);
    if !cx.app.edits.is_empty()
        && menu::item(
            ui,
            Icon::Documents,
            "Open edits…",
            &cx.app.edits.len().to_string(),
        )
    {
        cx.view.ask(Dialog::Edits, String::new());
        ui.close();
    }
    if menu::item(ui, Icon::Sliders, "Settings…", "") {
        cx.view.ask(Dialog::Settings, String::new());
        ui.close();
    }
}

mod destinations;
pub use destinations::{host, places};
