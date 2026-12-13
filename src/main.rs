#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod askpass;
mod destination;
mod files;
mod hosts;
mod pane;
mod remote;
mod tailscale;
mod transfer;
mod ui;
mod workspace;

use eframe::egui;

fn app_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/elsewhere.png"))
        .expect("bundled icon")
}

fn main() -> eframe::Result {
    if std::env::var_os("ELSEWHERE_ASKPASS").is_some() {
        askpass::run();
    }
    let start = destination::Launch::read(std::env::args_os().skip(1));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("elsewhere")
            .with_inner_size([1240.0, 768.0])
            .with_min_inner_size([400.0, 420.0])
            .with_drag_and_drop(true)
            .with_icon(app_icon()),
        centered: true,
        clipboard_shortcuts: false,
        ..Default::default()
    };
    eframe::run_native(
        "Elsewhere",
        options,
        Box::new(move |cc| {
            ui::install(&cc.egui_ctx);
            // At large row offsets, rounding can keep an overscroll spring
            // repainting indefinitely after End. Stop at the folder boundary.
            cc.egui_ctx
                .all_styles_mut(|s| s.spacing.scroll.kinetic.rubber_band = false);
            Ok(Box::new(app::App::new(&cc.egui_ctx, start)?))
        }),
    )
}
