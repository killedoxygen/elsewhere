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

#[tokio::test]
async fn restart_boundaries_preserve_the_old_copy_and_reject_wrong_prefixes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let src = dir.path().join("from");
    let dst = dir.path().join("to");
    let mut bytes = vec![0; 2 * 128 * 1024 + 19];
    let mut rng = fastrand::Rng::with_seed(473);
    rng.fill(&mut bytes);
    fs::write(&src, &bytes)?;
    let worker = engine();
    for cut in [
        0,
        1,
        32767,
        32768,
        32769,
        131071,
        131072,
        131073,
        bytes.len() - 1,
        bytes.len(),
    ]
    .into_iter()
    .chain((0..90).map(|_| rng.usize(1..bytes.len())))
    {
        fs::write(&dst, "original")?;
        let mut task = Transfer::new(
            Node::Local(src.clone()),
            Node::Local(dst.clone()),
            Kind::File,
        );
        task.policy = Policy::Replace;
        task.resume = true;
        let Node::Local(part) = task.partial()? else {
            unreachable!()
        };
        let mut wrong = bytes[..cut.max(1)].to_vec();
        wrong[cut / 2] ^= 0x80;
        fs::write(&part, &wrong)?;
        assert!(task.run(worker.clone(), Arc::default()).await.is_err());
        assert_eq!(fs::read(&dst)?, b"original");
        assert_eq!(fs::read(&part)?, wrong);
        fs::write(&part, &bytes[..cut])?;
        let p = Arc::new(Progress::default());
        task.run(worker.clone(), p.clone()).await?;
        assert_eq!(p.reused.load(Relaxed), cut as u64);
        assert_eq!(fs::read(&dst)?, bytes);
        assert!(!part.exists());
    }
    Ok(())
}

#[tokio::test]
async fn resume_rewrites_unacknowledged_tail_and_rejects_changed_source() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let src = dir.path().join("source");
    let dst = dir.path().join("dest");
    let worker = engine();
    fs::write(&src, b"abcdefghij")?;
    fs::write(&dst, b"old version")?;
    let mut task = Transfer::new(
        Node::Local(src.clone()),
        Node::Local(dst.clone()),
        Kind::File,
    );
    task.policy = Policy::Replace;
    task.interrupted_source = Some(task.from.file(&worker.pool).await?);
    task.resume = true;
    task.confirmed = Some(4);
    let Node::Local(part) = task.partial()? else {
        unreachable!()
    };
    fs::write(&part, b"abcdXXgh")?;
    fs::write(&src, b"abcdefghij changed")?;
    let error = task.run(worker.clone(), Arc::default()).await.unwrap_err();
    assert!(error.is::<RestartRequired>());
    assert!(error.to_string().contains("Start over"));
    assert_eq!(fs::read(&dst)?, b"old version");
    assert_eq!(fs::read(&part)?, b"abcdXXgh");

    fs::write(&src, b"abcdefghij")?;
    task.interrupted_source = Some(task.from.file(&worker.pool).await?);
    let p = Arc::<Progress>::default();
    task.run(worker, p.clone()).await?;
    assert_eq!(p.reused.load(Relaxed), 4);
    assert_eq!(fs::read(dst)?, b"abcdefghij");
    assert!(!part.exists());
    Ok(())
}

#[tokio::test]
async fn lost_rename_reply_requires_matching_contents_before_reporting_success() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let src = dir.path().join("source");
    let dst = dir.path().join("out");
    let engine = engine();
    fs::write(&src, b"saved")?;
    fs::write(&dst, b"other")?;
    let mut task = Transfer::new(Node::Local(src), Node::Local(dst.clone()), Kind::File);
    task.policy = Policy::Replace;
    task.publish_pending = true;
    task.resume = true;
    task.interrupted_source = Some(task.from.file(&engine.pool).await?);
    let error = task.run(engine.clone(), Arc::default()).await.unwrap_err();
    assert!(error.is::<Conflict>());
    assert_eq!(fs::read(&dst)?, b"other");

    fs::write(&dst, b"saved")?;
    let progress = Arc::<Progress>::default();
    progress.configure(true, None);
    task.run(engine.clone(), progress.clone()).await?;
    assert_eq!(progress.reused.load(Relaxed), 5);
    assert_eq!(progress.verified.load(Relaxed), 1);
    use sha2::{Digest, Sha256};
    assert_eq!(
        progress.digest.get(),
        Some(&format!("{:x}", Sha256::digest(b"saved")))
    );
    assert_eq!(fs::read(&dst)?, b"saved");
    assert!(task.partial()?.stamp(&engine.pool).await?.is_none());

    task.guard = Some(Guard {
        source: Some([9; 32]),
        ..Default::default()
    });
    let error = task.run(engine, Arc::default()).await.unwrap_err();
    assert!(error.is::<Conflict>());
    Ok(())
}

#[tokio::test]
async fn a_retained_stage_does_not_authorize_republishing_after_a_lost_reply() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let src = dir.path().join("input");
    let dst = dir.path().join("output");
    fs::write(&src, b"sent")?;
    fs::write(&dst, b"edit")?;
    let mut task = Transfer::new(Node::Local(src), Node::Local(dst.clone()), Kind::File);
    task.policy = Policy::Replace;
    task.publish_pending = true;
    task.resume = true;
    let Node::Local(part) = task.partial()? else {
        unreachable!()
    };
    fs::write(&part, b"sent")?;
    let error = task.run(engine(), Arc::default()).await.unwrap_err();
    assert!(error.is::<Conflict>());
    assert_eq!(fs::read(&dst)?, b"edit");
    assert_eq!(fs::read(&part)?, b"sent");

    fs::write(&dst, b"sent")?;
    let progress = Arc::<Progress>::default();
    task.run(engine(), progress.clone()).await?;
    assert_eq!(progress.reused.load(Relaxed), 4);
    assert!(!progress.publishing.load(Relaxed));
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn same_size_replacement_with_restored_mtime_invalidates_the_revision() -> Result<()> {
    use super::publication::Revision;
    let dir = tempfile::tempdir()?;
    let dst = dir.path().join("output");
    let other = dir.path().join("other");
    fs::write(&dst, b"old")?;
    let node = Node::Local(dst.clone());
    let pool = Pool::new();
    let stamp = node.file(&pool).await?;
    let original = Revision::capture(&node, &pool, true).await?;
    fs::write(&other, b"new")?;
    fs::File::open(&other)?.set_modified(stamp.modified.unwrap())?;
    fs::rename(other, &dst)?;
    assert_eq!(stamp, node.file(&pool).await?);
    assert_ne!(original, Revision::capture(&node, &pool, true).await?);
    Ok(())
}
