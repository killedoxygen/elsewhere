use super::*;
use crate::files::{Edit, Location, edit};
use crate::remote::Remote;
use tokio::process::Command;

#[tokio::test]
async fn cancellation_stops_before_writing() {
    let p = Progress::default();
    p.cancel.store(true, Relaxed);
    let mut out = vec![];
    assert!(p.stream(&b"data"[..], &mut out).await.is_err());
    assert!(out.is_empty());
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
    let (home, _) = Location::Remote(".".into()).list(Some(&remote)).await?;
    edit(&home, Some(&remote), Edit::NewFolder("incoming".into())).await?;
    let local = root.join("source");
    std::fs::create_dir_all(local.join("My files/empty"))?;
    let payload = vec![123u8; 3_123_456];
    std::fs::write(local.join("My files/ü 'quotes'.bin"), &payload)?;
    std::fs::write(local.join("My files/.hidden"), [])?;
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
    upload.run(engine.clone(), p.clone()).await?;
    assert_eq!(p.source.get().unwrap().0, Kind::Folder);
    assert_eq!(p.bytes.load(Relaxed), payload.len() as u64);
    let mut task = Transfer::new(incoming, Node::Local(root.join("My files")), Kind::Folder);
    task.run(engine.clone(), Arc::default()).await?;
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
            .sftp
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
