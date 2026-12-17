//! Reading a bounded piece of a file to show it.
mod pdf;
use crate::model::{Event, Model};
use anyhow::Result;
use engine::{
    Side,
    preview::{self, Content},
    transfer::{Guard, Node, Policy, Stamp, Transfer},
};
use explorer::{Entry, Kind};
use pdf::Pdf;
use std::sync::Arc;

/// A comparison is bound to the exact paths that were opened, including
/// children selected inside a tree. Refreshes cannot retarget its actions.
pub struct Version {
    pub file: Node,
    pub stamp: Stamp,
}

impl Version {
    fn new(file: Node, entry: &Entry) -> Self {
        Self {
            file,
            stamp: Stamp::from_entry(entry),
        }
    }
}

pub type Versions = Arc<[Version; 2]>;

#[derive(Default)]
pub enum Preview {
    #[default]
    Closed,
    Loading(u64, tokio::task::JoinHandle<()>),
    Text(u64, Arc<preview::Lines>, bool),
    Picture(Arc<gpui::RenderImage>),
    Pdf(Box<Pdf>),
    LockedPdf(u64, Box<preview::pdf::Document>, bool),
    Details(String),
}

impl Model {
    /// Start reading the file on a row. Returns what is being read, for the sheet's heading.
    pub fn preview(&mut self, side: crate::model::PaneId, row: usize) -> Option<Node> {
        let file = self.folders.front(side).row_node(row)?;
        self.close_preview();
        let pane = self.pane_mut(side);
        pane.select(row, false, false);
        pane.scroll_to = Some(row);
        self.read_preview(Side::Left, file.clone());
        Some(file)
    }

    /// Issue two independent, bounded reads only when the user asks for both
    /// versions. A preview never changes the transfer selection or direction.
    pub fn preview_versions(&mut self, side: crate::model::PaneId) -> Option<Versions> {
        let tab = self.folders.front(side);
        let row = tab.folder.selected.iter().next()?;
        let entry = tab.folder.at(row);
        if entry.kind != Kind::File {
            return None;
        }
        let file = tab.row_node(row)?;
        let opposite = self.folders.other(side)?;
        let other = self.node(opposite)?.child(&entry.name).ok()?;
        if file == other {
            self.notice("Both panes show the same file.");
            return None;
        }
        let Some(twin) = self
            .pane(opposite)
            .entries
            .iter()
            .find(|e| e.name == entry.name && e.kind == Kind::File)
        else {
            self.notice("No file with that name in the other folder.");
            return None;
        };
        let mut versions = [Version::new(file, entry), Version::new(other, twin)];
        if self.folders.side(side) == Side::Right {
            versions.swap(0, 1);
        }
        self.close_preview();
        for s in [Side::Left, Side::Right] {
            self.read_preview(s, versions[s as usize].file.clone());
        }
        Some(Arc::new(versions))
    }

    pub fn send_version(&mut self, versions: &Versions, side: Side, keep_both: bool) {
        let source = &versions[side as usize];
        let dest = &versions[side.opposite() as usize];
        let to = if keep_both {
            match dest
                .file
                .parent()
                .child(&crate::model::copy_name(dest.file.name()))
            {
                Ok(copy) => copy,
                Err(err) => return self.notice(err.to_string()),
            }
        } else {
            dest.file.clone()
        };
        let mut task = Transfer::new(source.file.clone(), to, Kind::File);
        task.guard = Some(Guard {
            source_info: Some((source.stamp.size, source.stamp.modified)),
            approved: (!keep_both).then(|| dest.stamp.clone()),
            ..Default::default()
        });
        if !keep_both {
            task.policy = Policy::Replace;
        }
        self.add_tasks(vec![task]);
    }

    fn read_preview(&mut self, side: Side, file: Node) {
        let token = fastrand::u64(..);
        let pool = self.pool.clone();
        let work =
            self.dispatch(async move { Event::Preview(token, preview::read(file, pool).await) });
        self.preview[side as usize] = Preview::Loading(token, work);
    }
    pub fn close_preview(&mut self) {
        for preview in std::mem::take(&mut self.preview) {
            if let Preview::Loading(_, handle) = preview {
                handle.abort();
            }
        }
    }

    pub fn unlock_pdf(&mut self, token: u64, password: zeroize::Zeroizing<String>) {
        let Some(index) = self
            .preview
            .iter()
            .position(|p| matches!(p, Preview::LockedPdf(id, ..) if *id == token))
        else {
            return;
        };
        let Preview::LockedPdf(_, document, _) = std::mem::take(&mut self.preview[index]) else {
            unreachable!()
        };
        let work =
            self.dispatch(async move { Event::Preview(token, document.unlock(password).await) });
        self.preview[index] = Preview::Loading(token, work);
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
            Ok(Content::LockedPdf(document, failed)) => Preview::LockedPdf(token, document, failed),
            Ok(Content::Pdf(document)) => Preview::Pdf(Pdf::start(
                token,
                document,
                &self.runtime,
                self.send.clone(),
            )),
            Ok(Content::Text(words, more)) => Preview::Text(token, Arc::new(words.into()), more),
            Ok(Content::Details(text)) => Preview::Details(text),
            Err(error) => Preview::Details(format!("Couldn’t open preview. {error}")),
        }
    }
}
