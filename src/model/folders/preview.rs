//! Reading a bounded piece of a file to show it.
use crate::model::{Event, Model};
use anyhow::Result;
use engine::{
    Side,
    preview::{self, Content},
    transfer::Node,
};
use std::sync::Arc;

#[derive(Default)]
pub enum Preview {
    #[default]
    Closed,
    Loading(u64, tokio::task::JoinHandle<()>),
    Text(u64, Arc<preview::Lines>, bool),
    Picture(Arc<gpui::RenderImage>),
    Details(String),
}

impl Model {
    /// Start reading the file on a row. Returns what is being read, for the sheet's heading.
    pub fn preview(&mut self, side: Side, row: usize) -> Option<Node> {
        if row >= self.pane(side).rows() {
            return None;
        }
        let at = self.pane(side).location(row);
        let file = Node::from_location(&at, self.folders.front(side).host().unwrap_or_default());
        self.close_preview();
        let pane = self.pane_mut(side);
        pane.select(row, false, false);
        pane.scroll_to = Some(row);
        self.read_preview(side, file.clone());
        Some(file)
    }

    /// Issue two independent, bounded reads only when the user asks for both
    /// versions. A preview never changes the transfer selection or direction.
    pub fn preview_versions(&mut self, name: &str) -> bool {
        let both = [Side::Left, Side::Right].map(|side| self.node(side)?.child(name).ok());
        let [Some(left), Some(right)] = both else {
            return false;
        };
        self.close_preview();
        self.read_preview(Side::Left, left);
        self.read_preview(Side::Right, right);
        true
    }

    fn read_preview(&mut self, side: Side, file: Node) {
        let token = fastrand::u64(..);
        let send = self.send.clone();
        let pool = self.pool.clone();
        self.preview[side as usize] = Preview::Loading(
            token,
            self.runtime.spawn(async move {
                let result = preview::read(file, pool).await;
                send.send(Event::Preview(token, result));
            }),
        );
    }
    pub fn close_preview(&mut self) {
        for preview in std::mem::take(&mut self.preview) {
            if let Preview::Loading(_, handle) = preview {
                handle.abort();
            }
        }
    }

    pub(in crate::model) fn ready(&mut self, token: u64, result: Result<Content>) {
        let Some(slot) = self
            .preview
            .iter_mut()
            .find(|p| matches!(p,Preview::Loading(n,_) if *n==token))
        else {
            return;
        };
        *slot = match result {
            Ok(Content::Picture(img)) => Preview::Picture(kit::image_frame(img)),
            Ok(Content::Text(words, more)) => Preview::Text(token, Arc::new(words.into()), more),
            Ok(Content::Details(text)) => Preview::Details(text),
            Err(error) => Preview::Details(format!("Couldn’t open preview. {error}")),
        }
    }
}
