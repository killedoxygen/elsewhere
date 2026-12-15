use super::*;
use crate::files::{Edit, edit};
use crate::remote::Remote;
use explorer::Location;
use std::path::PathBuf;
use tokio::process::Command;

pub(super) fn engine() -> Engine {
    Engine {
        pool: Pool::new(),
        slots: Arc::new(Semaphore::new(PARALLEL_FILES)),
    }
}

pub(super) fn local_copy(dir: &tempfile::TempDir) -> (Transfer, PathBuf, PathBuf) {
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    let task = Transfer::new(
        Node::Local(from.clone()),
        Node::Local(to.clone()),
        Kind::File,
    );
    (task, from, to)
}

#[tokio::test]
async fn cancellation_stops_before_writing() {
    let p = Progress::default();
    p.cancel.store(true, Relaxed);
    let mut out = vec![];
    assert!(p.stream(&b"data"[..], &mut out).await.is_err());
    assert!(out.is_empty());
}

#[tokio::test]
async fn single_file_comparison_does_not_replace_after_either_file_changed() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut task, from, to) = local_copy(&dir);
    std::fs::write(&from, "original")?;
    std::fs::write(&to, "existing")?;
    let engine = engine();
    task.policy = Policy::Replace;
    let reviewed = task.from.file(&engine.pool).await?;
    task.guard = Some(Guard {
        source_info: Some((reviewed.size, reviewed.modified)),
        approved: task.to.stamp(&engine.pool).await?,
        ..Default::default()
    });
    std::fs::write(&to, "concurrent edit")?;
    let error = task.run(engine.clone(), Arc::default()).await.unwrap_err();
    assert!(error.is::<Conflict>());
    assert_eq!(std::fs::read_to_string(&to)?, "concurrent edit");

    task.guard.as_mut().unwrap().approved = task.to.stamp(&engine.pool).await?;
    std::fs::write(&from, "changed since comparison")?;
    let error = task.run(engine, Arc::default()).await.unwrap_err();
    assert!(error.to_string().contains("source changed"));
    assert_eq!(std::fs::read_to_string(to)?, "concurrent edit");
    Ok(())
}

// Exercises a real OpenSSH subsystem over pipes without logging in to a host.
#[tokio::test]
#[ignore = "requires openssh-sftp-server"]
async fn openssh_round_trip() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let server =
        std::env::var_os("SFTP_SERVER").unwrap_or_else(|| "/usr/lib/openssh/sftp-server".into());
    let mut command = Command::new(&server);
    command.current_dir(root);
    let (remote, _exited) = Remote::start(command).await?;
    let (home, _) = crate::files::list(&Location::Remote(".".into()), Some(&remote)).await?;
    edit(&home, Some(&remote), Edit::NewFolder("incoming".into())).await?;
    let local = root.join("source");
    std::fs::create_dir_all(local.join("My files/empty"))?;
    let payload = vec![123u8; 3_123_456];
    std::fs::write(local.join("My files/ü 'quotes'.bin"), &payload)?;
    std::fs::write(local.join("My files/.hidden"), [])?;
    let saved_date = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1234567890);
    std::fs::File::open(local.join("My files/.hidden"))?.set_modified(saved_date)?;
    let remote = Arc::new(remote);
    let engine = Engine {
        pool: Pool::from([("studio".to_owned(), remote.clone())]),
        slots: Arc::new(Semaphore::new(PARALLEL_FILES)),
    };
    let incoming = Node::Remote(
        "studio".into(),
        home.child("incoming").child("My files").label(),
    );
    let upload = Transfer::new(
        Node::Local(local.join("My files")),
        incoming.clone(),
        Kind::Folder,
    );
    let p = Arc::new(Progress::default());
    p.file_options(FileLimit::new(1), true);
    upload.run(engine.clone(), p.clone()).await?;
    assert_eq!(p.source.get().unwrap().kind, Kind::Folder);
    assert_eq!(p.bytes.load(Relaxed), payload.len() as u64);
    let mut task = Transfer::new(incoming, Node::Local(root.join("My files")), Kind::Folder);
    let options = Arc::new(Progress::default());
    options.file_options(FileLimit::new(2), true);
    task.run(engine.clone(), options).await?;
    assert_eq!(
        std::fs::metadata(root.join("My files/.hidden"))?.modified()?,
        saved_date
    );
    assert_eq!(
        std::fs::read(root.join("My files/ü 'quotes'.bin"))?,
        payload
    );
    assert!(root.join("My files/empty").is_dir());
    assert!(root.join("My files/.hidden").exists());
    assert!(task.run(engine.clone(), Arc::default()).await.is_err());
    let dest = home.child("incoming").child("My files");
    edit(
        &dest,
        Some(&remote),
        Edit::Rename(".hidden".into(), "new".into()),
    )
    .await?;
    task = Transfer::new(
        Node::Remote("studio".into(), dest.child("new").label()),
        Node::Local(root.join("new")),
        Kind::File,
    );
    std::fs::write(root.join("new"), b"keep")?;
    assert!(task.run(engine.clone(), Arc::default()).await.is_err());
    assert_eq!(std::fs::read(root.join("new"))?, b"keep");
    std::mem::swap(&mut task.from, &mut task.to);
    assert!(task.run(engine.clone(), Arc::default()).await.is_err());
    assert!(
        remote
            .sftp()?
            .read(dest.child("new").label())
            .await?
            .is_empty()
    );
    task.policy = Policy::Replace;
    task.run(engine.clone(), Arc::default()).await?;
    assert_eq!(std::fs::read(root.join("incoming/My files/new"))?, b"keep");

    let mut second = Command::new(&server);
    second.current_dir(root);
    let (other, _closed) = Remote::start(second).await?;
    let mut relay = engine.clone();
    relay.pool.insert("archive".into(), Arc::new(other));
    let mut task = Transfer::new(
        Node::Remote("studio".into(), dest.child("ü 'quotes'.bin").label()),
        Node::Remote("archive".into(), home.child("copy.bin").label()),
        Kind::File,
    );
    let Node::Remote(_, part) = task.partial()? else {
        unreachable!()
    };
    std::fs::write(&part, &payload[..12345])?;
    task.resume = true;
    task.run(relay, Arc::default()).await?;
    assert_eq!(std::fs::read(root.join("copy.bin"))?, payload);
    assert!(!std::path::Path::new(&part).exists());
    edit(&dest, Some(&remote), Edit::Delete("new".into(), Kind::File)).await?;
    Ok(())
}

// Break only the local test server's input partway through a replacement.
#[cfg(unix)]
#[tokio::test]
#[ignore = "requires openssh-sftp-server"]
async fn openssh_interrupted_replacement_is_resumable() -> Result<()> {
    use std::{fs, time::Duration};
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let server =
        std::env::var_os("SFTP_SERVER").unwrap_or_else(|| "/usr/lib/openssh/sftp-server".into());
    let local = root.join("source");
    let remote = root.join("destination");
    let mut bytes = vec![0; 3 * 1024 * 1024 + 29];
    fastrand::Rng::with_seed(73).fill(&mut bytes);
    fs::write(&local, &bytes)?;
    fs::write(&remote, b"original")?;
    let mut task = Transfer::new(
        Node::Local(local),
        Node::Remote("studio".into(), remote.to_str().unwrap().into()),
        Kind::File,
    );
    task.policy = Policy::Replace;
    let engine = |remote| Engine {
        pool: Pool::from([("studio".to_owned(), Arc::new(remote))]),
        slots: Arc::new(Semaphore::new(PARALLEL_FILES)),
    };
    let mut limited = Command::new("sh");
    // BSD dd buffers until a block is full. Forward even the nine-byte
    // SFTP handshake immediately, then cut the stream during the upload.
    limited
        .args([
            "-c",
            r#"dd bs=1 count=638976 2>/dev/null | "$1""#,
            "fixture",
        ])
        .arg(&server)
        .current_dir(root);
    let (interrupted, _) =
        tokio::time::timeout(Duration::from_secs(8), Remote::start(limited)).await??;
    let result = tokio::time::timeout(
        Duration::from_secs(8),
        task.run(engine(interrupted), Arc::default()),
    )
    .await?;
    assert!(result.is_err());
    assert_eq!(fs::read(&remote)?, b"original");
    let Node::Remote(_, part) = task.partial()? else {
        unreachable!()
    };
    let prefix = fs::read(&part)?;
    assert!(!prefix.is_empty() && prefix.len() < bytes.len());
    assert_eq!(prefix, bytes[..prefix.len()]);
    let mut fresh = Command::new(server);
    fresh.current_dir(root);
    let (connected, _) = Remote::start(fresh).await?;
    task.resume = true;
    let progress = Arc::new(Progress::default());
    task.run(engine(connected), progress.clone()).await?;
    assert_eq!(progress.reused.load(Relaxed), prefix.len() as u64);
    assert_eq!(fs::read(&remote)?, bytes);
    assert!(!std::path::Path::new(&part).exists());
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "requires openssh-sftp-server"]
async fn openssh_folder_access_links_permissions_and_thumbnails() -> Result<()> {
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };
    let dir = tempfile::tempdir()?;
    let gallery = dir.path().join("gallery");
    fs::create_dir(&gallery)?;
    let outside = dir.path().join("original");
    fs::write(&outside, "untouched")?;
    let initial = outside.metadata()?.permissions();
    symlink("../original", gallery.join("outside"))?;
    symlink("missing", gallery.join("missing"))?;
    image::RgbaImage::new(520, 312).save(gallery.join("photo.png"))?;
    let server =
        std::env::var_os("SFTP_SERVER").unwrap_or_else(|| "/usr/lib/openssh/sftp-server".into());
    let (remote, _lost) = Remote::start(Command::new(server)).await?;
    let folder = Node::Remote("studio".into(), gallery.to_string_lossy().into());
    let (_, items) = crate::files::list(&folder.location(), Some(&remote)).await?;
    let details = |name: &str| items.iter().find(|e| e.name == name).unwrap().details;
    assert_eq!(details("outside").target_exists, Some(true));
    assert_eq!(details("missing").target_exists, Some(false));
    assert!(details("photo.png").owner.is_some() && details("photo.png").group.is_some());
    let pool = Pool::from([("studio".into(), Arc::new(remote))]);
    assert_eq!(
        crate::preview::thumbnail(&folder.child("photo.png")?, &pool)
            .await?
            .width(),
        216
    );
    let plan = permissions::Plan::prepare(vec![folder], &pool, || false).await?;
    assert_eq!((plan.count(), plan.skipped), (2, 2));
    plan.apply(&pool, 0o700).await?;
    assert_eq!(
        gallery.join("photo.png").metadata()?.permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(initial, outside.metadata()?.permissions());
    Ok(())
}
