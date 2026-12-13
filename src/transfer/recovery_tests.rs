use super::*;
use std::fs;

fn engine() -> Engine {
    Engine {
        pool: Pool::new(),
        slots: Arc::new(Semaphore::new(PARALLEL_FILES)),
    }
}

#[tokio::test]
async fn paused_copy_checks_its_prefix_and_publishes_only_when_complete() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let src = dir.path().join("source");
    let dst = dir.path().join("dest");
    let bytes = vec![47; 300_001];
    fs::write(&src, &bytes)?;
    let mut task = Transfer::new(Node::Local(src), Node::Local(dst.clone()), Kind::File);
    let Node::Local(part) = task.partial()? else {
        unreachable!()
    };
    let paused = Arc::new(Progress::default());
    paused.pause.store(true, Relaxed);
    assert!(task.run(engine(), paused).await.is_err());
    assert!(!dst.exists());

    fs::write(&part, b"wrong")?;
    assert!(task.run(engine(), Arc::default()).await.is_err());
    task.resume = true;
    assert!(task.run(engine(), Arc::default()).await.is_err());
    assert_eq!(fs::read(&part)?, b"wrong");
    assert!(!dst.exists());
    fs::write(&part, &bytes[..163_111])?;
    let p = Arc::new(Progress::default());
    task.run(engine(), p.clone()).await?;
    assert!(!part.exists());
    assert_eq!(fs::read(dst)?, bytes);
    assert_eq!(p.bytes.load(Relaxed), bytes.len() as u64);
    Ok(())
}

#[tokio::test]
async fn merge_only_replaces_when_approved() -> Result<()> {
    let root = tempfile::tempdir()?;
    let a = root.path().join("a");
    let b = root.path().join("b");
    fs::create_dir_all(&a)?;
    fs::create_dir_all(&b)?;
    fs::write(a.join("same"), b"new")?;
    fs::write(b.join("same"), b"old")?;
    fs::write(a.join("extra"), b"copy")?;
    fs::write(b.join("other"), b"keep")?;
    let mut task = Transfer::new(Node::Local(a.clone()), Node::Local(b.clone()), Kind::Folder);
    let error = task.run(engine(), Arc::default()).await.unwrap_err();
    assert!(error.is::<Conflict>());
    assert!(!b.join("extra").exists());
    task.policy = Policy::SkipExisting;
    let p = Arc::new(Progress::default());
    task.run(engine(), p.clone()).await?;
    assert_eq!(p.skipped.load(Relaxed), 1);
    assert_eq!(fs::read(b.join("same"))?, b"old");
    assert_eq!(fs::read(b.join("extra"))?, b"copy");
    task.policy = Policy::Replace;
    task.run(engine(), Arc::default()).await?;
    assert_eq!(fs::read(b.join("same"))?, b"new");
    assert_eq!(fs::read(b.join("other"))?, b"keep");
    task.to = Node::Local(a.join("recursive"));
    assert!(task.run(engine(), Arc::default()).await.is_err());
    assert!(!a.join("recursive").exists());
    Ok(())
}

#[tokio::test]
async fn history_preserves_resume_identity_and_guards() -> Result<()> {
    let mut task = Transfer::new(
        Node::Remote("studio".into(), "/a".into()),
        Node::Remote("work".into(), "/b".into()),
        Kind::File,
    );
    task.guard = Some(Guard {
        source: Some([1; 32]),
        destination: Some([2; 32]),
        ..Default::default()
    });
    task.resume = true;
    let bytes = serde_json::to_vec(&task)?;
    let stored: Transfer = serde_json::from_slice(&bytes)?;
    assert_eq!(task.partial()?, stored.partial()?);
    assert_eq!(stored.hosts().collect::<Vec<_>>(), ["studio", "work"]);
    assert_eq!(stored.guard.unwrap().destination, Some([2; 32]));
    Ok(())
}
