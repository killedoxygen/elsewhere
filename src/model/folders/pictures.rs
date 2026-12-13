//! Small pictures of the picture files on this computer, for layouts that show a file as
//! itself. Each is read once, off the window thread, and only a bounded number are kept.
use crate::model::{Event, Model};
use std::{path::PathBuf, sync::Arc};

/// The most pictures kept at once. Past it the oldest go, and are read again if wanted.
const KEPT: usize = 600;
/// A file larger than this is drawn as its object: decoding it would cost too much.
pub const LARGEST: u64 = 24 * 1024 * 1024;

pub enum Picture {
    Reading,
    Ready(Arc<gpui::RenderImage>),
    /// The file is not a picture that can be read.
    Unreadable,
}

/// Whether a name looks like a picture this build can decode.
pub fn readable(name: &str) -> bool {
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        extension.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp"
    )
}

impl Model {
    /// Start reading a small picture of a file, unless that is already under way.
    pub fn want_picture(&mut self, path: PathBuf) {
        if self.pictures.contains_key(&path) {
            return;
        }
        if self.pictures.len() >= KEPT {
            // Simple and bounded: start over rather than track which was seen last.
            self.pictures.clear();
        }
        self.pictures.insert(path.clone(), Picture::Reading);
        let send = self.send.clone();
        self.runtime.spawn_blocking(move || {
            let small = image::ImageReader::open(&path)
                .ok()
                .and_then(|reader| reader.with_guessed_format().ok())
                .and_then(|reader| reader.decode().ok())
                .map(|picture| picture.thumbnail(216, 138).to_rgba8());
            send.send(Event::Picture(path, small));
        });
    }

    pub(in crate::model) fn pictured(&mut self, path: PathBuf, small: Option<image::RgbaImage>) {
        // A reply for a picture that was dropped in the meantime is not kept.
        if let Some(slot) = self.pictures.get_mut(&path) {
            *slot = match small {
                Some(pixels) => Picture::Ready(kit::image_frame(pixels)),
                None => Picture::Unreadable,
            };
        }
    }
}
