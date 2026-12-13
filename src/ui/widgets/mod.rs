//! Primitives. Each draws one thing, knows nothing about the app, and
//! reports what happened through an egui `Response`.
pub mod button;
pub mod check;
pub mod dialog;
pub mod field;
pub mod menu;
pub mod motion;
pub mod progress;
pub mod row;
pub mod stop;
pub mod surface;
pub mod text;

use eframe::egui::{Rect, pos2, vec2};

/// A rectangle from its corner and size.
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
