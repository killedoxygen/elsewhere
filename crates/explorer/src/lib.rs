//! A file manager's folders, and the views that draw them.
//!
//! The model knows nothing about where listings come from. A host reads a folder however it
//! likes, hands the entries to a [`Folder`], and the folder keeps the order, the filter, the
//! selection and the history. With the `view` feature the same folder can be drawn.
mod entry;
pub mod folder;
mod location;
#[cfg(feature = "view")]
pub mod view;

pub use entry::{Details, Entry, Kind};
pub use folder::Folder;
pub use location::{InvalidName, Location, join, validate_name};
