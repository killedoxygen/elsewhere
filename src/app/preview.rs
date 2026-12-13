use super::*;
use crate::workspace::preview::{self, Content};

#[derive(Default)]
pub enum Preview {
    #[default]
    Closed,
    Loading(u64, tokio::task::JoinHandle<()>),
    Text(String, bool),
    Picture(Arc<gpui::RenderImage>),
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
        let pane = self.pane_mut(side);
        pane.select(row, false, false);
        pane.scroll_to = Some(row);
        self.view.preview(side, row, file.clone());
        self.read_preview(side, file);
    }

    /// Issue two independent, bounded reads only when the user asks for both
    /// versions. A preview never changes the transfer selection or direction.
    pub fn preview_versions(&mut self, entries: [crate::files::Entry; 2]) {
        let name = &entries[0].name;
        let (Ok(local), Ok(remote)) = (
            self.node(Side::Local).child(name),
            self.node(Side::Remote).child(name),
        ) else {
            return;
        };
        self.close_preview();
        self.view.versions(entries, self.active);
        self.read_preview(Side::Local, local);
        self.read_preview(Side::Remote, remote);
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

    pub(super) fn ready(&mut self, token: u64, result: Result<Content>) {
        let Some(slot) = self
            .preview
            .iter_mut()
            .find(|p| matches!(p,Preview::Loading(n,_) if *n==token))
        else {
            return;
        };
        *slot = match result {
            Ok(Content::Picture(img)) => Preview::Picture(crate::ui::image_frame(img)),
            Ok(Content::Text(words, more)) => Preview::Text(words, more),
            Ok(Content::Details(text)) => Preview::Details(text),
            Err(error) => Preview::Details(format!("Couldn’t open preview. {error}")),
        }
    }
}
