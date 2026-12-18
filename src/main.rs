#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod askpass;
mod cli;
mod launch;
mod model;
#[cfg(all(test, unix))]
#[path = "../tests/performance/bench.rs"]
mod performance;
mod ui;

fn main() -> anyhow::Result<()> {
    if std::env::var_os("ELSEWHERE_ASKPASS").is_some() {
        askpass::run();
    }
    if let Some(result) = cli::run_if_requested() {
        return result;
    }
    #[cfg(target_os = "linux")]
    launch::pin_fuse_helper();
    let start = launch::Launch::read(std::env::args_os().skip(1));
    let (wake, updates) = async_channel::bounded(1);
    let model = model::Model::new(start, wake)?;
    kit::window::launch(
        "Elsewhere",
        "elsewhere",
        kit::window::Frame::Own,
        [1240., 768.],
        [400., 420.],
        move |window, cx| ui::Desktop::new(model, updates, window, cx),
    );
    Ok(())
}
