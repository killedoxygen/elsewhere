use super::*;
use crate::workspace::preview::{self, Content};

#[derive(Default)]
pub enum Preview {
    #[default]
    Closed,
    Loading(u64, tokio::task::JoinHandle<()>),
    Text(String, bool),
    Picture(egui::TextureHandle),
    Details(String),
}

impl App {
    pub fn preview(&mut self, side: Side, row: usize) {
        if row >= self.pane(side).visible.len() {
            return;
        }
        let Ok(file) = self.node(side).child(&self.pane(side).at(row).name) else {
            return;
        };
        self.close_preview();
        let token = fastrand::u64(..);
        let send = self.send.clone();
        let pool = self.pool.clone();
        let pane = self.pane_mut(side);
        pane.select(row, false, false);
        pane.scroll_to = Some(row);
        self.view.preview(side, row, file.clone());
        self.preview = Preview::Loading(
            token,
            self.runtime.spawn(async move {
                let result = preview::read(file, pool).await;
                send.send(Event::Preview(token, result));
            }),
        );
    }
    pub fn close_preview(&mut self) {
        if let Preview::Loading(_, handle) = std::mem::take(&mut self.preview) {
            handle.abort();
        }
    }
    pub(super) fn ready(&mut self, token: u64, result: Result<Content>) {
        if !matches!(self.preview, Preview::Loading(n, _) if n == token) {
            return;
        }
        self.preview = match result {
            Ok(Content::Picture(img)) => Preview::Picture(self.send.0.load_texture(
                "quick-look",
                img,
                egui::TextureOptions::LINEAR,
            )),
            Ok(Content::Text(words, more)) => Preview::Text(words, more),
            Ok(Content::Details(text)) => Preview::Details(text),
            Err(error) => Preview::Details(format!("Couldn’t open preview. {error}")),
        }
    }
}
