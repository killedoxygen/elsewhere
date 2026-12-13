//! The interface.
//!
//! - `theme`, `icons`, `format`: tokens and vocabulary. Nothing here knows about the app.
//! - `widgets`: primitives built on those. Each draws one thing.
//! - `model`: what the views show, worked out from app state and unit tested.
//! - `state`: what the interface remembers between frames.
//! - `actions`: everything a view can ask the app to do.
//! - `views`: whole regions of the window, composed from widgets.
mod actions;
mod clipboard;
mod controller;
mod format;
mod icons;
mod model;
mod state;
mod theme;
mod views;
mod widgets;

pub use state::View;
pub use theme::install;

use crate::app::App;
use eframe::egui::{self, Ui, ViewportCommand};
use state::Dialog;

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        clipboard::translate(input, ctx.text_edit_focused(), || self.clipboard_text());
    }

    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.update();
        if self.view.quitting && !self.busy() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if ctx.input(|i| i.viewport().close_requested())
            && (self.busy() || (!self.view.quitting && !self.edits.is_empty()))
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if !self.view.quitting {
                self.view.ask(Dialog::Quit, String::new());
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        // Views borrow the app to read and the view state to change. Whatever they want
        // done to the app comes back as actions, applied once the frame is drawn.
        let mut view = std::mem::take(&mut self.view);
        let mut out = Vec::new();
        views::show(
            ui,
            &mut actions::Cx {
                app: self,
                view: &mut view,
                out: &mut out,
            },
        );
        self.view = view;
        for action in out {
            self.apply(action);
        }
    }
}
