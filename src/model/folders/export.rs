//! Materialize a remote selection for an application that needs local paths.
#![forbid(unsafe_code)]
use crate::model::{Event, Model, TabId};
use anyhow::{Context, Result, ensure};
use engine::transfer::{Bandwidth, Engine, FileLimit, Node, Progress, Transfer};
use explorer::{
    Kind, Location,
    view::{DownloadedFiles, DragDownload},
};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering::Relaxed},
};

pub struct Export {
    pub(super) directory: tempfile::TempDir,
    pub paths: Vec<PathBuf>,
}

pub(super) struct DesktopExport {
    pub(super) items: Vec<(Node, Kind)>,
    engine: Engine,
    pub(super) session: Option<(String, std::sync::Weak<engine::remote::Remote>)>,
    pub(super) bandwidth: Option<Arc<Bandwidth>>,
    files: Arc<FileLimit>,
    verify: bool,
    preserve_modified: bool,
}

impl Model {
    #[cfg(target_os = "linux")]
    pub fn drag_report(&self) -> impl Fn(String) + Send + 'static + use<> {
        self.send.report()
    }

    pub(super) fn desktop_export(&self, items: Vec<(Node, Kind)>) -> DesktopExport {
        DesktopExport {
            items,
            engine: self.engine(),
            session: None,
            bandwidth: self.bandwidth.clone(),
            files: self.file_limit.clone(),
            verify: self.preferences.verify_copies,
            preserve_modified: self.preferences.preserve_modified,
        }
    }

    pub(super) fn remote_export(
        &self,
        key: TabId,
        items: &[(Location, Kind)],
    ) -> Result<DesktopExport> {
        ensure!(!items.is_empty(), "Choose files to drag.");
        let tab = self.folders.tab(key).context("The folder is closed.")?;
        let host = tab.host().context("Choose a remote folder.")?;
        let remote = self
            .pool
            .get(host)
            .context("The remote folder is disconnected.")?;
        let items = items
            .iter()
            .map(|(at, kind)| {
                let node = tab.node_at(at.clone()).context("The source changed.")?;
                ensure!(
                    matches!(kind, Kind::File | Kind::Folder),
                    "Links and special files can’t be dragged out."
                );
                explorer::validate_name(node.name())?;
                Ok((node, *kind))
            })
            .collect::<Result<_>>()?;
        let mut export = self.desktop_export(items);
        // An unclaimed drop must not keep a disconnected host alive, or
        // resolve its alias to a different connection later.
        export.engine.pool.clear();
        export.session = Some((host.to_owned(), Arc::downgrade(remote)));
        Ok(export)
    }

    /// The native source polls this only when it needs the files. Dropping
    /// the future also cancels a running copy.
    pub fn remote_drag_paths(
        &mut self,
        key: TabId,
        items: &[(Location, Kind)],
    ) -> Option<DragDownload> {
        let export = self
            .remote_export(key, items)
            .map_err(|e| self.notice(e.to_string()))
            .ok()?;
        #[cfg(target_os = "linux")]
        let notice = "Downloading files for the drop…";
        #[cfg(not(target_os = "linux"))]
        let notice = "Downloading… Keep holding the mouse button until the file icon appears.";
        let runtime = self.runtime.handle().clone();
        let send = self.send.clone();
        Some(Box::pin(async move {
            let (mut tx, rx) = tokio::sync::oneshot::channel();
            let status = send.clone();
            runtime.spawn(async move {
                let result = {
                    let copy = export.run("elsewhere-drag-", tx.closed());
                    tokio::pin!(copy);
                    tokio::select! {
                        result = &mut copy => result,
                        _ = tokio::time::sleep(std::time::Duration::from_millis(350)) => {
                            status.send(Event::Notice(notice.into()));
                            copy.await
                        }
                    }
                };
                let _ = tx.send(result);
            });
            match rx.await.ok()? {
                Ok(Export { directory, paths }) => {
                    Some(DownloadedFiles {
                        paths,
                        keep: Box::new(move || {
                            send.send(Event::DroppedFiles(directory));
                            send.send(Event::Notice("Files ready. Keep Elsewhere open until the upload or copy finishes.".into()));
                        }),
                    })
                }
                Err(error) => {
                    send.send(Event::Notice(format!(
                        "Couldn’t download for dragging: {error:#}"
                    )));
                    None
                }
            }
        }))
    }
}

pub(super) fn private_directory(prefix: &str) -> Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(prefix).rand_bytes(16);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let dir = builder.tempdir()?;
    ensure!(
        dir.path().is_absolute(),
        "Temporary files need an absolute path."
    );
    Ok(dir)
}

impl DesktopExport {
    /// Keep each basename, even for equal names selected in different branches.
    /// Both the advertised paths and the actual downloads use this layout.
    pub(super) fn paths(&self, root: &std::path::Path) -> Result<Vec<PathBuf>> {
        ensure!(!self.items.is_empty(), "Choose files to copy.");
        self.items
            .iter()
            .enumerate()
            .map(|(index, (src, kind))| {
                ensure!(
                    matches!(kind, Kind::Folder | Kind::File),
                    "Links and special files can’t be copied."
                );
                explorer::validate_name(src.name())?;
                let parent = if self.items.len() > 1 {
                    root.join(index.to_string())
                } else {
                    root.to_owned()
                };
                Ok(parent.join(src.name()))
            })
            .collect()
    }

    pub(super) async fn run(
        self,
        prefix: &str,
        cancelled: impl Future<Output = ()>,
    ) -> Result<Export> {
        self.download(private_directory(prefix)?, cancelled).await
    }

    pub(super) async fn download(
        mut self,
        directory: tempfile::TempDir,
        cancelled: impl Future<Output = ()>,
    ) -> Result<Export> {
        if let Some((host, session)) = self.session.take() {
            self.engine.pool.insert(
                host,
                session
                    .upgrade()
                    .context("The remote folder is disconnected.")?,
            );
        }
        let paths = self.paths(directory.path())?;
        tokio::pin!(cancelled);
        for ((src, kind), path) in self.items.into_iter().zip(&paths) {
            if paths.len() > 1 {
                tokio::fs::create_dir(path.parent().context("Missing export folder")?).await?;
            }
            let dest = Node::Local(path.clone());
            let meter = Arc::new(Progress::for_export());
            meter.configure(self.verify, self.bandwidth.clone());
            meter.file_options(self.files.clone(), self.preserve_modified);
            let task = Transfer::new(src, dest, kind);
            let copy = task.run(self.engine.clone(), meter.clone());
            tokio::pin!(copy);
            tokio::select! {
                result = &mut copy => result?,
                _ = &mut cancelled => {
                    // Let the engine settle its writers before removing the directory.
                    meter.cancel.store(true, Relaxed);
                    let _ = copy.await;
                    anyhow::bail!("Canceled");
                }
            }
            let meta = tokio::fs::symlink_metadata(path).await?;
            ensure!(
                (kind == Kind::Folder && meta.is_dir()) || (kind == Kind::File && meta.is_file()),
                "The source type changed during the download."
            );
            ensure!(
                meter.skipped.load(Relaxed) == 0,
                "Some files can’t be copied."
            );
        }
        Ok(Export { directory, paths })
    }
}

#[cfg(test)]
pub(super) fn files(paths: &[PathBuf]) -> DesktopExport {
    DesktopExport {
        items: paths
            .iter()
            .map(|p| (Node::Local(p.clone()), Kind::File))
            .collect(),
        engine: Engine {
            pool: Default::default(),
            slots: Arc::new(tokio::sync::Semaphore::new(2)),
        },
        session: None,
        bandwidth: None,
        files: FileLimit::new(2),
        verify: true,
        preserve_modified: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, future::pending, time::Duration};

    #[test]
    fn only_single_components_and_regular_kinds_can_be_offered() {
        let root = PathBuf::from("staging");
        let mut job = files(&[]);
        assert!(job.paths(&root).is_err());
        for path in ["/parent/..", "/parent/.", "/parent/", "/parent/bad\0name"] {
            job.items = vec![(Node::Remote("host".into(), path.into()), Kind::File)];
            assert!(job.paths(&root).is_err());
        }
        let name = Node::Remote("host".into(), "/parent/photo.jpg".into());
        for kind in [Kind::Link, Kind::Other] {
            job.items = vec![(name.clone(), kind)];
            assert!(job.paths(&root).is_err());
        }
    }

    #[tokio::test]
    async fn a_file_that_became_a_folder_is_not_exported() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("changed");
        fs::create_dir(&path)?;
        let result = files(&[path]).run("elsewhere-test-", pending()).await;
        assert!(matches!(result, Err(e) if e.to_string().contains("source type changed")));
        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn private_copy_strips_execute_bits_and_rejects_nested_links() -> Result<()> {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let root = tempfile::tempdir()?;
        let tree = root.path().join("tree");
        fs::create_dir(&tree)?;
        let file = tree.join("application");
        fs::write(&file, "data")?;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755))?;
        let ready = files(std::slice::from_ref(&file))
            .run("elsewhere-test-", pending())
            .await?;
        assert_eq!(
            ready.directory.path().metadata()?.permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            ready.paths[0].metadata()?.permissions().mode() & 0o777,
            0o600
        );
        symlink(&file, tree.join("link"))?;
        let mut batch = files(&[tree]);
        batch.items[0].1 = Kind::Folder;
        assert!(batch.run("elsewhere-test-", pending()).await.is_err());
        Ok(())
    }

    #[tokio::test]
    async fn duplicate_names_keep_both_contents_and_failed_batches_offer_nothing() -> Result<()> {
        let root = tempfile::tempdir()?;
        let sources = ["first", "second"].map(|name| root.path().join(name).join("photo.jpg"));
        for (src, body) in sources.iter().zip(["one", "two"]) {
            fs::create_dir(src.parent().unwrap())?;
            fs::write(src, body)?;
        }
        let download = files(&sources).run("elsewhere-test-", pending()).await?;
        for (path, body) in download.paths.iter().zip(["one", "two"]) {
            assert_eq!(path.file_name().unwrap(), "photo.jpg");
            assert_eq!(fs::read_to_string(path)?, body);
        }
        assert_eq!(download.paths.len(), 2);
        let paths = download.paths.clone();
        drop(download);
        assert!(paths.iter().all(|p| !p.exists()));

        fs::remove_file(&sources[1])?;
        assert!(
            files(&sources)
                .run("elsewhere-test-", pending())
                .await
                .is_err()
        );
        Ok(())
    }

    #[tokio::test]
    async fn cancelling_a_slow_download_stops_the_copy() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("slow");
        fs::write(&path, [42u8; 8192])?;
        let mut batch = files(&[path]);
        batch.bandwidth = Bandwidth::new(1);
        let result = tokio::time::timeout(
            Duration::from_secs(3),
            batch.run(
                "elsewhere-test-",
                tokio::time::sleep(Duration::from_millis(50)),
            ),
        )
        .await?;
        assert!(matches!(result, Err(error) if error.to_string() == "Canceled"));
        Ok(())
    }
}
