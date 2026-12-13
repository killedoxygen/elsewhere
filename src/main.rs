#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod askpass;
mod cli;
mod launch;
#[cfg(all(test, unix))]
#[path = "../tests/performance/bench.rs"]
mod performance;
mod rows;
mod ui;

// Scaffolding while the app moves onto the crates. Each of these goes away with the module
// that still spells the old path.
use engine::{hosts, remote, tailscale, transfer};
mod destination {
    pub use crate::launch::Launch;
    pub use engine::address::*;
}
mod files {
    pub use engine::files::*;
    pub use explorer::{Entry, Kind, Location};
}
mod pane {
    pub use engine::Side;
    pub use explorer::Folder as Pane;
    pub use explorer::folder::*;
}
mod workspace {
    pub use engine::book::{Book, Pair, sites};
    pub use engine::{compare, editor, preview, search, store};
}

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
