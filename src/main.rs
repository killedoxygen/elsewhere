#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod askpass;
mod cli;
mod destination;
mod files;
mod hosts;
mod pane;
#[cfg(all(test, unix))]
#[path = "../tests/performance/bench.rs"]
mod performance;
mod remote;
mod rows;
mod tailscale;
mod transfer;
mod ui;
mod workspace;

fn main() -> anyhow::Result<()> {
    if std::env::var_os("ELSEWHERE_ASKPASS").is_some() {
        askpass::run();
    }
    if let Some(result) = cli::run_if_requested() {
        return result;
    }
    let start = destination::Launch::read(std::env::args_os().skip(1));
    let (wake, updates) = async_channel::bounded(1);
    let model = app::App::new(start, wake)?;
    ui::launch(
        "Elsewhere",
        ui::Frame::Rail,
        [1240., 768.],
        [400., 420.],
        move |window, cx| ui::Desktop::new(model, updates, window, cx),
    );
    Ok(())
}
