//! The keyboard. Every shortcut ends in an action or a change of view state.
use crate::{
    pane::{Nav, Side},
    ui::{
        actions::{Action, Cx},
        state::Dialog,
        theme::metric,
    },
};
use eframe::egui::*;

pub fn handle(ctx: &Context, cx: &mut Cx) {
    if cx.view.dialog.is_some() || Popup::is_any_open(ctx) {
        return;
    }
    let app = cx.app;
    let side = app.active;
    let key = |key| ctx.input(|i| i.key_pressed(key));
    // Read modifiers from the key event itself. The frame's modifiers can lag a fast chord.
    let held = ctx.input(|i| {
        i.events
            .iter()
            .find_map(|e| match e {
                Event::Key {
                    pressed: true,
                    modifiers,
                    ..
                } => Some(*modifiers),
                _ => None,
            })
            .unwrap_or(i.modifiers)
    });
    if held.command && key(Key::K) {
        cx.emit(Action::ChooseHost);
        return;
    }
    if app.connecting() && key(Key::Escape) {
        cx.emit(Action::CancelConnect);
        return;
    }
    if held.command && key(Key::J) && !cx.connected() && !cx.app.jobs.is_empty() {
        cx.view.transfers = !cx.view.transfers;
        return;
    }
    if !cx.connected() {
        if key(Key::F5) || (held.command && key(Key::R)) {
            cx.emit(Action::ReloadHosts);
        }
        return;
    }
    if ctx.text_edit_focused() {
        return;
    }
    if held.command && key(Key::J) {
        cx.view.transfers = !cx.view.transfers;
        return;
    }
    if held.command && key(Key::B) && ctx.content_rect().width() >= metric::SIDEBAR_FROM {
        cx.view.sidebar = Some(!cx.view.frame.sidebar);
        return;
    }
    if key(Key::Tab) {
        cx.emit(Action::Focus(match side {
            Side::Local => Side::Remote,
            Side::Remote => Side::Local,
        }));
        return;
    }
    let pane = app.pane(side);
    let total = pane.visible.len();
    let focus = pane.focus;
    let select = |row: usize| Action::Select {
        side,
        row,
        extend: held.shift,
        toggle: false,
        reveal: true,
    };
    if (held.command && key(Key::C))
        || ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Copy)))
    {
        if !pane.selected.is_empty() {
            cx.emit(Action::Copy(side, false));
        }
    } else if (held.command && key(Key::V))
        || ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Paste(_))))
    {
        cx.emit(Action::Paste(side));
    } else if key(Key::Space)
        && let Some(i) = focus
    {
        cx.emit(Action::Preview(side, i));
    } else if held.command
        && key(Key::E)
        && let Some(entry) = pane.selection().next()
        && entry.kind == crate::files::Kind::File
        && let Ok(node) = app.node(side).child(&entry.name)
    {
        cx.emit(Action::EditFile(node));
    } else if held.command && held.shift && key(Key::S) {
        cx.emit(Action::Compare(side));
    } else if held.command && key(Key::D) {
        if let Some(pair) = app.pair() {
            cx.view.ask(Dialog::Pin, pair.name);
        }
    } else if held.command && key(Key::L) {
        cx.view.ask(Dialog::GoTo(side), pane.path.label());
    } else if held.command && key(Key::F) {
        if let Some(other) = cx.view.search.take() {
            cx.emit(Action::Filter(other, String::new()));
        }
        cx.view.open_search(side);
    } else if held.command && (key(Key::H) || key(Key::Period)) {
        cx.emit(Action::ToggleHidden);
    } else if key(Key::F5) || (held.command && key(Key::R)) {
        cx.emit(Action::Refresh(side));
        cx.emit(Action::ReloadHosts);
    } else if held.command && held.shift && key(Key::N) {
        cx.view.ask(Dialog::NewFolder(side), String::new());
    } else if held.command && key(Key::A) {
        cx.emit(Action::SelectAll(side));
    } else if held.alt && key(Key::ArrowLeft) {
        cx.emit(Action::History(side, Nav::Back));
    } else if held.alt && key(Key::ArrowRight) {
        cx.emit(Action::History(side, Nav::Forward));
    } else if key(Key::Backspace) || ((held.alt || held.command) && key(Key::ArrowUp)) {
        cx.emit(Action::History(side, Nav::Go));
    } else if key(Key::Escape) {
        cx.emit(Action::Deselect(side));
    } else if key(Key::Enter) && held.command {
        cx.emit(Action::Send(side));
    } else if key(Key::Enter)
        && let Some(row) = focus
    {
        cx.emit(Action::Open(side, row));
    } else if total > 0 && key(Key::Home) {
        cx.emit(select(0));
    } else if total > 0 && key(Key::End) {
        cx.emit(select(total - 1));
    } else if total > 0 && key(Key::ArrowDown) {
        cx.emit(select(focus.map_or(0, |row| (row + 1).min(total - 1))));
    } else if total > 0 && key(Key::ArrowUp) {
        cx.emit(select(focus.unwrap_or(total).saturating_sub(1)));
    } else if (key(Key::F2) || key(Key::Delete)) && pane.selected.len() == 1 {
        let Some(entry) = pane.selection().next() else {
            return;
        };
        let name = entry.name.clone();
        if key(Key::F2) {
            cx.view.ask(Dialog::Rename(side, name.clone()), name);
        } else {
            cx.view
                .ask(Dialog::Delete(side, name, entry.kind), String::new());
        }
    }
}
