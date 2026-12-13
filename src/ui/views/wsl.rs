use crate::ui::{
    actions::{Action, Cx},
    widgets::{field::Focus, row},
};
use eframe::egui::*;

pub fn show(ui: &mut Ui, take: &dyn Fn(&mut Ui, f32) -> Rect, cx: &mut Cx) {
    let title = take(ui, 34.);
    row::caption(ui, title, "Windows Subsystem for Linux");
    if row::caption_action(
        ui,
        title,
        if cx.app.distros.is_empty() {
            "Show distributions"
        } else {
            "Refresh"
        },
    )
    .clicked()
    {
        cx.emit(Action::Wsl(None));
    }
    for distro in &cx.app.distros {
        let prefix = format!("wsl://{distro}/");
        if ui
            .selectable_label(cx.view.address.starts_with(&prefix), distro)
            .clicked()
        {
            cx.view.address = prefix;
            cx.view.connect.focus = Focus::Take;
            cx.view.connect.cursor = None;
            cx.emit(Action::Wsl(Some(distro.clone())));
        }
    }
}
