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

const WIDTH: f32 = 224.;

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
    if !single {
        return;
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
    view_rows(ui, cx);
}

/// The local pane's chip: places on this computer.
pub fn places(ui: &mut Ui, cx: &mut Cx) {
    menu::begin(ui, 204.);
    let here = &cx.app.local.path;
    let mut go = None;
    for place in &cx.view.places {
        if Item::new(place.icon, place.name)
            .checked(&place.location == here)
            .show(ui)
            .clicked()
        {
            go = Some(place.location.clone());
            ui.close();
        }
    }
    if let Some(location) = go {
        cx.emit(Action::Navigate(Side::Local, location));
    }
}

/// The remote pane's chip: who you are connected to, then where else you could go.
pub fn host(ui: &mut Ui, cx: &mut Cx) {
    let app = cx.app;
    menu::begin(ui, 248.);
    let address = app
        .hosts
        .iter()
        .find(|h| h.alias == app.target)
        .map(|h| h.detail())
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| app.target.clone());
    menu::note(ui, Icon::Host, &address);
    let others: Vec<_> = app
        .hosts
        .iter()
        .filter(|h| h.alias != app.target)
        .take(6)
        .collect();
    if !others.is_empty() {
        menu::gap(ui);
        menu::caption(ui, "Switch to");
        for other in others {
            if menu::item(ui, Icon::Host, &other.alias, "") {
                cx.emit(Action::Connect(other.alias.clone()));
                ui.close();
            }
        }
    }
    if menu::item(
        ui,
        Icon::Search,
        "Another host…",
        &keys(ui, Modifiers::COMMAND, Key::K),
    ) {
        cx.emit(Action::ChooseHost);
        ui.close();
    }
    menu::gap(ui);
    if menu::item(ui, Icon::Refresh, "Reconnect", "") {
        cx.emit(Action::Reconnect);
        ui.close();
    }
    if Item::new(Icon::Eject, &format!("Disconnect from {}", app.target))
        .kind(menu::Kind::Danger)
        .show(ui)
        .clicked()
    {
        cx.emit(Action::Disconnect);
        ui.close();
    }
}

/// View options on their own, for the welcome page.
pub fn view(ui: &mut Ui, cx: &mut Cx) {
    menu::begin(ui, WIDTH);
    view_rows(ui, cx);
    menu::gap(ui);
    if menu::item(ui, Icon::Refresh, "Reload SSH hosts", "") {
        cx.emit(Action::ReloadHosts);
        ui.close();
    }
}

fn view_rows(ui: &mut Ui, cx: &mut Cx) {
    let hidden = if cx.app.show_hidden {
        "Hide hidden files"
    } else {
        "Show hidden files"
    };
    if menu::item(ui, Icon::Eye, hidden, &keys(ui, Modifiers::COMMAND, Key::H)) {
        cx.emit(Action::ToggleHidden);
        ui.close();
    }
    if Item::new(Icon::Sliders, "Reduce motion")
        .checked(cx.view.preferences.reduce_motion)
        .show(ui)
        .clicked()
    {
        let preferences = &mut cx.view.preferences;
        preferences.reduce_motion = !preferences.reduce_motion;
        preferences.apply_motion(ui.ctx());
        preferences.save();
        ui.close();
    }
    menu::gap(ui);
    menu::caption(ui, "Appearance");
    let themes = [
        ThemePreference::System,
        ThemePreference::Light,
        ThemePreference::Dark,
    ];
    let current = ui.ctx().options(|o| o.theme_preference);
    let at = themes.iter().position(|t| *t == current).unwrap_or(0);
    if let Some(chosen) = menu::switch(ui, &["System", "Light", "Dark"], at) {
        ui.ctx().set_theme(themes[chosen]);
    }
}
