use super::*;
use anyhow::{Context, ensure};

pub struct Export {
    pub _directory: tempfile::TempDir,
    pub paths: Vec<PathBuf>,
}

#[derive(Default)]
pub struct Clipboard {
    system: Option<arboard::Clipboard>,
    references: Vec<(Node, Kind)>,
    export: Option<Export>,
    serial: u64,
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
    fn read(&mut self) -> Result<Vec<(Node, Kind)>> {
        if let Ok(paths) = self.system()?.get().file_list()
            && !paths.is_empty()
        {
            if self.export.as_ref().is_some_and(|e| paths == e.paths) {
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

impl App {
    pub fn clipboard_text(&mut self) -> Option<String> {
        self.clipboard.system().ok()?.get_text().ok()
    }

    pub fn copy(&mut self, side: Side, desktop: bool) {
        let items = self.selection(side);
        if let Err(error) = self.clipboard.set(items.clone()) {
            self.notice(error.to_string());
            return;
        }
        if side == Side::Local {
            self.notice("Files copied to the clipboard.");
            return;
        }
        if !desktop {
            self.notice("Copied. Paste into a folder here or on another connected host.");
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
    pub(super) fn exported(&mut self, serial: u64, result: Result<Export>) {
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
    pub fn paste(&mut self, side: Side) {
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
                self.send_to(items, self.node(side));
            }
            Err(err) => self.notice(err.to_string()),
        }
    }
}
