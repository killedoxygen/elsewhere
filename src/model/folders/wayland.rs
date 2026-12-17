//! Wayland receivers can stop reading the URI list at mouse-up. Give GPUI
//! the final filenames immediately. Only their parent is virtual, and
//! looking up that link waits for a complete private download.
//! No names from the remote host are interpreted by the filesystem.
#![forbid(unsafe_code)]

use super::export::{DesktopExport, Export, private_directory};
use crate::model::{Event, Model, Sender, TabId};
use anyhow::{Context, Result, ensure};
use engine::transfer::Node;
use explorer::{Kind, Location};
use fuser::{
    BackgroundSession, Config, Errno, FileAttr, FileHandle, FileType, Filesystem, Generation,
    INodeNo, MountOption, ReplyAttr, ReplyData, ReplyEntry, Request, SessionACL,
};
use ring::rand::{SecureRandom, SystemRandom};
use std::{
    collections::HashMap,
    ffi::OsStr,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::PathBuf,
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant, UNIX_EPOCH},
};
use tempfile::TempDir;
use tokio::{runtime::Handle, sync::oneshot};

const TTL: Duration = Duration::from_secs(1);
const UNCLAIMED: Duration = Duration::from_secs(120);

#[derive(Default)]
pub(in crate::model) struct Wayland {
    mount: Option<Mount>,
    fallback: Option<Fallback>,
}

struct Fallback {
    key: TabId,
    session: Weak<engine::remote::Remote>,
    items: Vec<(Node, Kind)>,
    result: async_channel::Receiver<(Instant, Export)>,
}

struct Mount {
    // Drop the session before removing the empty mount point.
    _session: BackgroundSession,
    root: TempDir,
    fs: Directory,
}

type Links = Arc<Mutex<HashMap<u64, Link>>>;

struct Link {
    name: String,
    attr: FileAttr,
    state: Delivery,
}

enum Delivery {
    Pending {
        start: Option<oneshot::Sender<()>>,
        lookups: Vec<ReplyEntry>,
    },
    Ready(TempDir),
}

#[derive(Clone)]
struct Directory {
    links: Links,
    uid: u32,
    gid: u32,
}

impl Model {
    pub fn wayland_paths(
        &mut self,
        key: TabId,
        items: &[(Location, Kind)],
    ) -> Option<Vec<PathBuf>> {
        let export = self
            .remote_export(key, items)
            .map_err(|e| self.notice(e.to_string()))
            .ok()?;
        if self.wayland.mount.is_none() && self.wayland.fallback.is_none() {
            match Mount::new() {
                Ok(mount) => self.wayland.mount = Some(mount),
                Err(error) => eprintln!("Automatic Wayland file delivery unavailable: {error:#}"),
            }
        }
        if let Some(mount) = &self.wayland.mount {
            return mount
                .offer(export, self.runtime.handle(), self.send.clone())
                .map_err(|e| self.notice(e.to_string()))
                .ok();
        }

        // Sandboxes may disable FUSE. Prepare the exact selection for the
        // next gesture without changing the clipboard or exposing a partial.
        let (_, session) = export.session.as_ref()?;
        if let Some(previous) = &self.wayland.fallback
            && previous.key == key
            && previous.session.ptr_eq(session)
            && previous.items == export.items
        {
            match previous.result.try_recv() {
                Ok((at, ready)) if at.elapsed() < UNCLAIMED => {
                    self.dropped_files.push(ready.directory);
                    self.wayland.fallback = None;
                    return Some(ready.paths);
                }
                Err(async_channel::TryRecvError::Empty) => {
                    self.notice("Still downloading. Drag again when the files are ready.");
                    return None;
                }
                _ => {}
            }
        }
        let (tx, result) = async_channel::bounded(1);
        self.wayland.fallback = Some(Fallback {
            key,
            session: session.clone(),
            items: export.items.clone(),
            result,
        });
        self.notice("FUSE is unavailable. Downloading files for a second drag…");
        let send = self.send.clone();
        self.runtime.spawn(async move {
            let result = export.run("elsewhere-drag-", tx.closed()).await;
            if tx.is_closed() {
                return;
            }
            match result {
                Ok(ready) => {
                    if tx.try_send((Instant::now(), ready)).is_ok() {
                        send.send(Event::Notice(
                            "Files ready. Drag the same selection again within two minutes.".into(),
                        ));
                    }
                }
                Err(error) => send.send(Event::Notice(format!(
                    "Couldn’t download for dragging: {error:#}"
                ))),
            }
        });
        None
    }
}

// fuser uses FUSERMOUNT_PATH or searches PATH. Avoid invoking a helper
// supplied by a working directory or a user-writable tools directory.
fn system_helper() -> bool {
    let candidate = std::env::var_os("FUSERMOUNT_PATH")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::split_paths(&std::env::var_os("PATH")?)
                .map(|dir| dir.join("fusermount3"))
                .find(|path| path.exists())
        });
    let Some(path) = candidate else { return false };
    matches!(
        path.to_str(),
        Some("/bin/fusermount3" | "/usr/bin/fusermount3")
    ) && path
        .metadata()
        .is_ok_and(|m| m.is_file() && m.uid() == 0 && m.mode() & 0o022 == 0)
}

impl Mount {
    fn new() -> Result<Self> {
        ensure!(
            std::path::Path::new("/dev/fuse").exists(),
            "FUSE is unavailable."
        );
        ensure!(
            system_helper(),
            "Use the system fusermount3 helper for file delivery."
        );
        let root = private_directory("elsewhere-files-")?;
        let owner = root.path().metadata()?;
        let fs = Directory {
            links: Links::default(),
            uid: owner.uid(),
            gid: owner.gid(),
        };
        let mut config = Config::default();
        config.acl = SessionACL::Owner;
        config.mount_options = vec![
            MountOption::FSName("elsewhere".into()),
            MountOption::RO,
            MountOption::NoSuid,
            MountOption::NoDev,
            MountOption::NoExec,
            MountOption::DefaultPermissions,
            MountOption::AutoUnmount,
        ];
        // Older helpers cannot monitor owner-only mounts. Preserve the
        // owner restriction there and still unmount on normal shutdown.
        let session = match fuser::spawn_mount(fs.clone(), root.path(), &config) {
            Err(e) if e.kind() == std::io::ErrorKind::InvalidInput => {
                config
                    .mount_options
                    .retain(|option| *option != MountOption::AutoUnmount);
                fuser::spawn_mount(fs.clone(), root.path(), &config)?
            }
            result => result?,
        };
        Ok(Self {
            _session: session,
            root,
            fs,
        })
    }

    fn offer(&self, export: DesktopExport, runtime: &Handle, send: Sender) -> Result<Vec<PathBuf>> {
        let directory = private_directory("elsewhere-drag-")?;
        let mut token = [0; 16];
        SystemRandom::new()
            .fill(&mut token)
            .map_err(|_| anyhow::anyhow!("Could not allocate a drag identifier"))?;
        let name = hex::encode(token);
        let ino = inode(&name).context("Invalid drag identifier")?;
        let paths = export.paths(&self.root.path().join(&name))?;
        let (start, claimed) = oneshot::channel();
        let attr = self
            .fs
            .attr(INodeNo(ino), directory.path().as_os_str().len() as u64);
        let link = Link {
            name,
            attr,
            state: Delivery::Pending {
                start: Some(start),
                lookups: Vec::new(),
            },
        };
        {
            let mut links = self
                .fs
                .links
                .lock()
                .map_err(|_| anyhow::anyhow!("File delivery stopped"))?;
            ensure!(!links.contains_key(&ino), "Duplicate drag identifier.");
            links.insert(ino, link);
        }
        let links = Arc::downgrade(&self.fs.links);
        runtime.spawn(async move {
            let ready = if let Ok(Ok(())) = tokio::time::timeout(UNCLAIMED, claimed).await {
                send.send(Event::Notice("Downloading files for the drop…".into()));
                match export.download(directory, std::future::pending()).await {
                    Ok(ready) => {
                        send.send(Event::Notice(
                            "Files ready. Keep Elsewhere open until the upload or copy finishes."
                                .into(),
                        ));
                        Some(ready.directory)
                    }
                    Err(error) => {
                        send.send(Event::Notice(format!(
                            "Couldn’t download for dragging: {error:#}"
                        )));
                        None
                    }
                }
            } else {
                None
            };
            let Some(links) = links.upgrade() else { return };
            let Ok(mut table) = links.lock() else { return };
            let Some(link) = table.get_mut(&ino) else {
                return;
            };
            let Delivery::Pending { lookups, .. } = &mut link.state else {
                return;
            };
            let lookups = std::mem::take(lookups);
            let success = ready.is_some();
            if let Some(dir) = ready {
                link.state = Delivery::Ready(dir);
            } else {
                table.remove(&ino);
            }
            drop(table);
            for reply in lookups {
                if success {
                    reply.entry(&TTL, &attr, Generation(0));
                } else {
                    reply.error(Errno::EIO);
                }
            }
        });
        Ok(paths)
    }
}

fn inode(name: &str) -> Option<u64> {
    let n = u64::from_str_radix(name.get(..16)?, 16).ok()?;
    (n > 1).then_some(n)
}

impl Directory {
    fn attr(&self, ino: INodeNo, size: u64) -> FileAttr {
        let root = ino == INodeNo::ROOT;
        FileAttr {
            ino,
            size,
            blocks: 0,
            atime: UNIX_EPOCH,
            mtime: UNIX_EPOCH,
            ctime: UNIX_EPOCH,
            crtime: UNIX_EPOCH,
            kind: if root {
                FileType::Directory
            } else {
                FileType::Symlink
            },
            perm: if root { 0o500 } else { 0o777 },
            nlink: if root { 2 } else { 1 },
            uid: self.uid,
            gid: self.gid,
            rdev: 0,
            flags: 0,
            blksize: 4096,
        }
    }
}

impl Filesystem for Directory {
    fn lookup(&self, _: &Request, parent: INodeNo, name: &OsStr, reply: ReplyEntry) {
        let Ok(mut table) = self.links.lock() else {
            return reply.error(Errno::EIO);
        };
        let Some(link) = name
            .to_str()
            .and_then(inode)
            .and_then(|ino| table.get_mut(&ino))
            .filter(|link| parent == INodeNo::ROOT && name == OsStr::new(&link.name))
        else {
            return reply.error(Errno::ENOENT);
        };
        // Linux coalesces concurrent lookups of the same missing parent.
        // Hold only these replies, so readlink never queues behind a transfer.
        if let Delivery::Pending { start, lookups } = &mut link.state {
            lookups.push(reply);
            if let Some(start) = start.take() {
                let _ = start.send(());
            }
            return;
        }
        let attr = link.attr;
        drop(table);
        reply.entry(&TTL, &attr, Generation(0));
    }

    fn getattr(&self, _: &Request, ino: INodeNo, _: Option<FileHandle>, reply: ReplyAttr) {
        if ino == INodeNo::ROOT {
            reply.attr(&TTL, &self.attr(ino, 0));
        } else if let Some(attr) = self
            .links
            .lock()
            .ok()
            .and_then(|t| t.get(&ino.0).map(|l| l.attr))
        {
            reply.attr(&TTL, &attr);
        } else {
            reply.error(Errno::ENOENT);
        }
    }

    fn readlink(&self, _: &Request, ino: INodeNo, reply: ReplyData) {
        let target = self
            .links
            .lock()
            .ok()
            .and_then(|table| match &table.get(&ino.0)?.state {
                Delivery::Ready(dir) => Some(dir.path().to_owned()),
                Delivery::Pending { .. } => None,
            });
        if let Some(path) = target {
            reply.data(path.as_os_str().as_bytes());
        } else {
            reply.error(Errno::ENOENT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::folders::export::files;
    use std::{fs, sync::mpsc};

    fn sender() -> Sender {
        let (events, _) = mpsc::channel();
        let (wake, _) = async_channel::bounded(1);
        Sender { events, wake }
    }

    #[test]
    fn identifiers_never_alias_root_or_invalid_utf8_boundaries() {
        for name in [
            "",
            "..",
            "abcd",
            "0000000000000000",
            "0000000000000001",
            "aaaaaaaaaaaaaaaé",
        ] {
            assert!(inode(name).is_none());
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires /dev/fuse and a system fusermount3"]
    async fn shared_readers_never_see_a_partial_batch() -> Result<()> {
        let mount = Mount::new()?;
        let root = tempfile::tempdir()?;
        let a = root.path().join("a % #.txt");
        let b = root.path().join("second");
        fs::write(&a, "first")?;
        fs::create_dir(&b)?;
        fs::write(b.join("nested"), "second")?;
        fs::write(b.join("slow"), [0; 512])?;
        let mut job = files(&[a.clone(), b]);
        job.bandwidth = engine::transfer::Bandwidth::new(1);
        job.items[1].1 = Kind::Folder;
        let paths = mount.offer(job, &Handle::current(), sender())?;
        // Advertising paths alone shouldn't open the source.
        fs::write(&a, "changed before first read")?;
        let mut readers = tokio::task::JoinSet::new();
        for _ in 0..96 {
            let paths = paths.clone();
            readers.spawn_blocking(move || -> Result<()> {
                assert_eq!(fs::read_to_string(&paths[0])?, "changed before first read");
                assert_eq!(fs::read_to_string(paths[1].join("nested"))?, "second");
                Ok(())
            });
        }
        while let Some(done) = readers.join_next().await {
            done??;
        }
        fs::remove_file(&a)?;
        assert_eq!(fs::read_to_string(&paths[0])?, "changed before first read");
        let link = paths[0].parent().unwrap().parent().unwrap();
        let mut other = link.file_name().unwrap().to_str().unwrap().to_string();
        other.replace_range(16.., "unknown");
        assert!(fs::read_link(mount.root.path().join(other)).is_err());

        let valid = root.path().join("valid");
        fs::write(&valid, "valid")?;
        let failed = mount.offer(files(&[valid, a]), &Handle::current(), sender())?;
        assert!(fs::read(&failed[0]).is_err());
        assert!(fs::read(&failed[1]).is_err());
        let point = mount.root.path().to_owned();
        drop(mount);
        assert!(!point.exists());
        Ok(())
    }
}
