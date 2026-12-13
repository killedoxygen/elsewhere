//! Whole regions of the window. Each reads the app, changes only view state,
//! and asks for everything else through an action.
mod connect;
mod dialogs;
mod file_list;
mod menus;
mod pane;
mod shortcuts;
mod sidebar;
mod toast;
mod transfers;
mod workspace;

use super::{
    actions::{Action, Cx},
    theme::Palette,
};
use eframe::egui::*;

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    let ctx = ui.ctx().clone();
    let bounds = ui.max_rect();
    ui.painter()
        .rect_filled(bounds, 0, Palette::get(ui).surface);
    shortcuts::handle(&ctx, cx);
    if cx.connected() {
        workspace::show(ui, bounds, cx);
    } else {
        connect::page(ui, bounds, cx);
    }
    // Files dropped from outside always go to the app. It knows whether there is anywhere to put them.
    let dropped: Vec<_> = ctx.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .map(|f| f.path().to_owned())
            .collect()
    });
    if !dropped.is_empty() && cx.view.dialog.is_none() {
        cx.emit(Action::Drop(dropped));
    }
    toast::show(ui, bounds, cx);
    dialogs::show(&ctx, cx);
}
