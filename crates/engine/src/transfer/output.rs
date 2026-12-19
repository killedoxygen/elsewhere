//! Optional receipts for fresh local copies. Only record entries this transfer
//! created. A later Undo must leave even a newly added child of a copy alone.
use super::{Node, Progress};
use anyhow::{Result, ensure};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};

#[derive(Clone, PartialEq, Eq)]
pub struct Version {
    #[cfg(unix)]
    id: (u64, u64),
    created: Option<SystemTime>,
    kind: fs::FileType,
    // Editing children changes a directory's own dates. Check its contents separately.
    file: Option<(u64, SystemTime)>,
}

impl Version {
    pub(crate) fn read(path: &Path) -> io::Result<Self> {
        Self::from_metadata(&path.symlink_metadata()?)
    }

    pub(crate) fn from_metadata(m: &fs::Metadata) -> io::Result<Self> {
        Ok(Self {
            #[cfg(unix)]
            id: {
                use std::os::unix::fs::MetadataExt;
                (m.dev(), m.ino())
            },
            created: m.created().ok(),
            kind: m.file_type(),
            file: if m.is_dir() {
                None
            } else {
                Some((m.len(), m.modified()?))
            },
        })
    }

    pub fn check(&self, path: &Path) -> Result<()> {
        ensure!(
            *self == Self::read(path)?,
            "{} changed. It was left in place.",
            path.display()
        );
        Ok(())
    }
}

#[derive(Default)]
pub struct Output(HashMap<PathBuf, Version>);

impl Output {
    pub fn single(path: &Path, version: Version) -> Self {
        Self(HashMap::from([(path.to_owned(), version)]))
    }

    pub fn tree(path: &Path) -> Result<Self> {
        let mut out = Self::default();
        walk(path, |path, version| {
            out.0.insert(path, version);
            Ok(())
        })?;
        Ok(out)
    }

    pub fn check(&self, path: &Path) -> Result<()> {
        // Stop at the first replacement, before descending into an unfamiliar tree.
        let mut seen = 0;
        walk(path, |child, version| {
            ensure!(
                self.0.get(&child) == Some(&version),
                "{} changed. It was left in place.",
                child.display()
            );
            seen += 1;
            Ok(())
        })?;
        ensure!(
            seen == self.0.len(),
            "{} changed. It was left in place.",
            path.display()
        );
        Ok(())
    }
}

fn walk(path: &Path, mut visit: impl FnMut(PathBuf, Version) -> Result<()>) -> Result<()> {
    let mut pending = vec![path.to_owned()];
    while let Some(path) = pending.pop() {
        let version = Version::read(&path)?;
        let children = if version.kind.is_dir() {
            Some(fs::read_dir(&path)?)
        } else {
            None
        };
        visit(path, version)?;
        if let Some(children) = children {
            for child in children {
                pending.push(child?.path());
            }
        }
    }
    Ok(())
}

impl Progress {
    pub fn track_output(&self) {
        self.output
            .get_or_init(|| Mutex::new(Some(Output::default())));
    }

    pub fn take_output(&self) -> Option<Output> {
        self.output
            .get()?
            .lock()
            .unwrap()
            .take()
            .filter(|o| !o.0.is_empty())
    }

    pub(super) async fn created(&self, node: &Node, staged: &Node) {
        if let (Some(out), Node::Local(path), Node::Local(staged)) =
            (self.output.get(), node, staged)
        {
            let staged = staged.clone();
            let version = tokio::task::spawn_blocking(move || Version::read(&staged)).await;
            let mut out = out.lock().unwrap();
            match version {
                Ok(Ok(version)) => {
                    if let Some(tree) = out.as_mut() {
                        tree.0.insert(path.clone(), version);
                    }
                }
                // A missing receipt disables Undo, never the copy.
                _ => *out = None,
            }
        }
    }
}
