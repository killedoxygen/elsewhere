use crate::ui::{
    actions::{Action, Cx},
    icons::Icon,
    state::Dialog,
    widgets::menu::{self, Item},
};
use eframe::egui::*;

/// View options on their own, for the welcome page.
pub fn view(ui: &mut Ui, cx: &mut Cx) {
    menu::begin(ui, 240.);
    hidden(ui, cx);
    options(ui, cx);
    menu::gap(ui);
    if menu::item(ui, Icon::Refresh, "Reload SSH hosts", "") {
        cx.emit(Action::ReloadHosts);
        ui.close();
    }
}

pub fn hidden(ui: &mut Ui, cx: &mut Cx) {
    let hidden = if cx.app.show_hidden {
        "Hide hidden files"
    } else {
        "Show hidden files"
    };
    if menu::item(
        ui,
        Icon::Eye,
        hidden,
        &ui.ctx()
            .format_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::H)),
    ) {
        cx.emit(Action::ToggleHidden);
        ui.close();
    }
}

pub fn options(ui: &mut Ui, cx: &mut Cx) {
    let popup = cx.view.dialog.is_none();
    if Item::new(Icon::Sliders, "Reduce motion")
        .checked(cx.view.preferences.reduce_motion)
        .show(ui)
        .clicked()
    {
        let preferences = &mut cx.view.preferences;
        preferences.reduce_motion = !preferences.reduce_motion;
        preferences.apply_motion(ui.ctx());
        preferences.save();
        if popup {
            ui.close();
        }
    }
    menu::gap(ui);
    if Item::new(Icon::Clock, "Remember activity")
        .checked(!cx.app.book.private)
        .show(ui)
        .on_hover_text(
            "Save recent folders and transfers locally. Turning this off clears history.",
        )
        .clicked()
    {
        cx.emit(Action::TogglePrivacy);
        if popup {
            ui.close();
        }
    }
    if (!cx.app.book.recent.is_empty() || !cx.app.jobs.is_empty())
        && menu::item(ui, Icon::Trash, "Clear recent activity", "")
    {
        cx.emit(Action::ClearHistory);
        if popup {
            ui.close();
        }
    }
    menu::gap(ui);
    if !cx.app.edits.is_empty()
        && menu::item(
            ui,
            Icon::Documents,
            "Open edits…",
            &cx.app.edits.len().to_string(),
        )
    {
        cx.view.ask(Dialog::Edits, String::new());
        if popup {
            ui.close();
        }
    }
    if menu::item(ui, Icon::Rename, "Text editor…", "") {
        cx.view.ask(
            Dialog::Editor,
            cx.app.book.editor.clone().unwrap_or_default(),
        );
        if popup {
            ui.close();
        }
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
