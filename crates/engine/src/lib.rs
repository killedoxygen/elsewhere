//! Everything Elsewhere does without a window: reach a place, read it, and copy between places.
pub mod address;
pub mod book;
pub mod compare;
pub mod editor;
pub mod files;
pub mod hosts;
pub mod preview;
pub mod remote;
pub mod search;
mod side;
pub mod store;
pub mod tailscale;
pub mod transfer;

pub use side::Side;
