//! Elsewhere's design system on GPUI: the tokens, the primitives every view is built from,
//! the glyph sheet, the one text field, and the window that holds them.
//!
//! Nothing here knows what a file is. Views take a [`Palette`] and build with [`row`],
//! [`col`], [`label`] and the controls; anything that reacts goes through [`Tap`].
mod chrome;
mod controls;
pub mod format;
mod halftone;
pub mod icons;
pub mod input;
mod layout;
pub mod line;
pub mod motion;
mod progress;
mod text;
pub mod theme;
mod tooltip;
pub mod window;

pub use chrome::{Layer, address, field, floating_button, ring, surface};
pub use controls::{
    ButtonLabel, Tap, button, cap, caps, control, control_face, folder_mark, primary, return_key,
    secondary, tick,
};
pub use halftone::halftone_corner;
pub use icons::{Icon, glyph, image_frame, object};
pub use input::Input;
pub use layout::{base, col, row};
pub use line::{Align, Line, answer, end_button, heading, line, opener, slot};
pub use progress::progress_fill;
pub use text::{PLAIN, STRONG, caption, detail, label, measure, word};
pub use theme::{Palette, metric, mix, radius};
pub use tooltip::Hint;
