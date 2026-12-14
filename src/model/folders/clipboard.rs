//! Copying files to paste somewhere else: another folder here, or the desktop.
use crate::model::PaneId;
use crate::model::{Event, Model};
use anyhow::{Context, Result, ensure};
use engine::transfer::{Node, Progress, Transfer};
use explorer::Kind;
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{Arc, atomic::Ordering::Relaxed},
};

pub struct Export {
    pub _directory: tempfile::TempDir,
    pub paths: Vec<PathBuf>,
}

#[derive(Default)]
pub struct Clipboard {
    system: Option<arboard::Clipboard>,
    references: Vec<(Node, Kind)>,
    /// The same set drives both row dimming and the next paste's move intent.
    cut: HashSet<Node>,
    /// Retire the copy confirmation on paste without clearing newer messages.
    feedback: Option<std::time::Instant>,
    export: Option<Export>,
    pub(in crate::model) serial: u64,
}

impl Clipboard {
    fn system(&mut self) -> Result<&mut arboard::Clipboard> {
        if self.system.is_none() {
            self.system = Some(arboard::Clipboard::new()?);
        }
        Ok(self.system.as_mut().unwrap())
    }
    fn label(&self) -> String {
        self.references
            .iter()
            .map(|(node, _)| node.label())
            .collect::<Vec<_>>()
            .join("\n")
    }
    fn set(&mut self, items: Vec<(Node, Kind)>) -> Result<()> {
        ensure!(!items.is_empty(), "Choose files to copy.");
        self.serial = self.serial.wrapping_add(1);
        self.cut.clear();
        self.references = items;
        self.export = None;
        let paths: Vec<_> = self
            .references
            .iter()
            .filter_map(|(p, _)| match p {
                Node::Local(p) => Some(p.clone()),
                _ => None,
            })
            .collect();
        if paths.is_empty() {
            let label = self.label();
            self.system()?.set_text(label)?;
        } else {
            self.system()?.set().file_list(&paths)?;
        }
        Ok(())
    }
    fn matches_local(&self, paths: &[PathBuf]) -> bool {
        paths.len() == self.references.len()
            && paths
                .iter()
                .zip(&self.references)
                .all(|(p, (node, _))| matches!(node,Node::Local(old) if p==old))
    }
    fn read(&mut self) -> Result<Vec<(Node, Kind)>> {
        if let Ok(paths) = self.system()?.get().file_list()
            && !paths.is_empty()
        {
            if self.export.as_ref().is_some_and(|e| paths == e.paths) || self.matches_local(&paths)
            {
                return Ok(self.references.clone());
            }
            return Ok(paths
                .into_iter()
                .map(|p| (Node::Local(p), Kind::File))
                .collect());
        }
        let text = self
            .system()?
            .get_text()
            .context("Copy files in Elsewhere or your file manager first.")?;
        ensure!(
            !self.references.is_empty() && text == self.label(),
            "The clipboard has no files."
        );
        Ok(self.references.clone())
    }
}

impl Model {
    fn clipboard_notice(&mut self, text: &str) {
        self.notice(text);
        self.clipboard.feedback = self.notice.as_ref().map(|(_, at)| *at);
    }

    pub fn copy(&mut self, side: PaneId, desktop: bool) {
        let items = self.selection(side);
        if let Err(error) = self.clipboard.set(items.clone()) {
            self.notice(error.to_string());
            return;
        }
        if self.folders.front(side).is_here() {
            self.clipboard_notice("Files copied to the clipboard.");
            return;
        }
        if !desktop {
            self.clipboard_notice("Copied. Paste into a folder here or on another connected host.");
            return;
        }
        let engine = self.engine();
        let send = self.send.clone();
        let serial = self.clipboard.serial;
        self.notice("Preparing files for your desktop…");
        self.runtime.spawn(async move {
            let result = async {
                let directory = tempfile::Builder::new()
                    .prefix("elsewhere-copy-")
                    .tempdir()?;
                let folder = Node::Local(directory.path().to_owned());
                let mut paths = Vec::new();
                for (src, kind) in items {
                    let dest = folder.child(src.name())?;
                    if let Node::Local(file) = &dest {
                        paths.push(file.clone());
                    }
                    let meter = Arc::new(Progress::default());
                    Transfer::new(src, dest, kind)
                        .run(engine.clone(), meter.clone())
                        .await?;
                    ensure!(
                        meter.skipped.load(Relaxed) == 0,
                        "Some files can’t be copied to the clipboard."
                    );
                }
                Ok(Export {
                    _directory: directory,
                    paths,
                })
            }
            .await;
            send.send(Event::Exported(serial, result));
        });
    }
    pub(in crate::model) fn exported(&mut self, serial: u64, result: Result<Export>) {
        if self.clipboard.serial != serial {
            return;
        }
        let result = result.and_then(|export| {
            let text = self.clipboard.label();
            let system = self.clipboard.system()?;
            ensure!(
                system.get_text().ok().as_ref() == Some(&text),
                "The clipboard has changed. Copy again to export."
            );
            system.set().file_list(&export.paths)?;
            self.clipboard.export = Some(export);
            Ok(())
        });
        self.notice(match result {
            Ok(()) => {
                "Ready to paste in your file manager. Keep Elsewhere open until you paste.".into()
            }
            Err(e) => e.to_string(),
        });
    }
    pub fn cut(&mut self, side: PaneId) {
        if let Err(error) = self.clipboard.set(self.selection(side)) {
            self.notice(error.to_string());
            return;
        }
        let clipboard = &mut self.clipboard;
        clipboard.cut = clipboard
            .references
            .iter()
            .map(|(node, _)| node.clone())
            .collect();
        self.clipboard_notice("Cut. Paste somewhere to move it there.");
    }

    pub fn cut_files(&self) -> &HashSet<Node> {
        &self.clipboard.cut
    }

    pub fn cancel_cut(&mut self) {
        self.clipboard.cut.clear();
        self.clipboard_notice("Cut canceled. Paste will copy the files.");
    }

    /// How many files a paste would bring, when the clipboard holds any of ours.
    pub fn pasteable(&self) -> usize {
        self.clipboard.references.len()
    }

    pub fn paste(&mut self, side: PaneId) {
        if let Some(at) = self.clipboard.feedback.take()
            && self.notice.as_ref().is_some_and(|(_, time)| *time == at)
        {
            self.notice = None;
        }
        let cut = !std::mem::take(&mut self.clipboard.cut).is_empty();
        match self.clipboard.read() {
            Ok(items) => {
                if let Some(host) = items
                    .iter()
                    .filter_map(|(p, _)| p.host())
                    .find(|host| !self.pool.contains_key(*host))
                {
                    self.notice(format!("Connect to {host} again before pasting."));
                    return;
                }
                let tab = self.folders.front(side);
                let Some(mut folder) = tab.node() else { return };
                if let Some(row) = tab.folder.insertion_parent() {
                    folder = Node::from_location(
                        &tab.folder.location(row),
                        tab.host().unwrap_or_default(),
                    );
                }
                // Clipboard ownership can change between Cut and Paste. Never move a
                // file from the system clipboard unless it was in that exact cut.
                let moving = cut && items == self.clipboard.references;
                if items
                    .iter()
                    .any(|(node, _)| &folder == node || folder.within(node))
                {
                    return self.notice("Choose a destination outside the folder you’re pasting.");
                }
                if !moving {
                    return self.paste_copies(items, Some(&folder));
                }
                // Within one place a move is a rename. Across places, or across disks of
                // this computer, it is a copy that removes what it copied once it has
                // arrived.
                let mut volumes = std::collections::HashMap::<Node, bool>::new();
                let mut renames = |node: &Node| {
                    if node.host() != folder.host() {
                        return false;
                    }
                    let from = node.parent();
                    *volumes
                        .entry(from.clone())
                        .or_insert_with(|| match (&from, &folder) {
                            (Node::Local(from), Node::Local(to)) => {
                                engine::files::same_volume(from, to)
                            }
                            _ => true,
                        })
                };
                let (near, far): (Vec<_>, Vec<_>) =
                    items.into_iter().partition(|(node, _)| renames(node));
                for (node, _) in near {
                    if node.parent() != folder {
                        self.edit(folder.clone(), engine::files::Edit::Take(node.location()));
                    }
                }
                self.move_to(far, folder);
            }
            Err(err) => self.notice(err.to_string()),
        }
    }
}
