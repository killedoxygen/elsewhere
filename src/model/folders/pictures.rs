//! Only request visible thumbnails. A slow server can occupy at most two reads,
//! and a refreshed listing never reuses pixels from the previous generation.
use crate::model::{Event, Model, TabId};
use engine::{preview, transfer::Node};
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

const KEPT: usize = 480;

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct PictureId {
    pub tab: TabId,
    pub generation: u64,
    pub file: Node,
}

pub enum Picture {
    Reading,
    Ready(Arc<gpui::RenderImage>),
    Unreadable,
}

#[derive(Default)]
pub struct Pictures {
    entries: HashMap<PictureId, Picture>,
    completed: VecDeque<PictureId>,
    reading: [usize; 2],
}

impl Pictures {
    pub fn get(&self, key: &PictureId) -> Option<&Picture> {
        self.entries.get(key)
    }

    fn begin(&mut self, key: &PictureId) -> bool {
        let remote = usize::from(key.file.host().is_some());
        if self.reading[remote] >= [4, 2][remote] || self.entries.contains_key(key) {
            return false;
        }
        self.reading[remote] += 1;
        self.entries.insert(key.clone(), Picture::Reading);
        true
    }

    fn finish(&mut self, key: PictureId, result: Picture) {
        self.reading[usize::from(key.file.host().is_some())] -= 1;
        if self.completed.len() >= KEPT
            && let Some(old) = self.completed.pop_front()
        {
            self.entries.remove(&old);
        }
        self.completed.push_back(key.clone());
        self.entries.insert(key, result);
    }
}

impl Model {
    pub fn want_picture(&mut self, key: PictureId) {
        if !self.pictures.begin(&key) {
            return;
        }
        let send = self.send.clone();
        let pool = self.pool.clone();
        self.runtime.spawn(async move {
            let small = preview::thumbnail(&key.file, &pool).await.ok();
            send.send(Event::Picture(key, small));
        });
    }

    pub(in crate::model) fn pictured(&mut self, key: PictureId, small: Option<image::RgbaImage>) {
        let result = match small {
            Some(pixels) => Picture::Ready(kit::image_frame(pixels)),
            None => Picture::Unreadable,
        };
        self.pictures.finish(key, result);
    }
}
