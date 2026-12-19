use super::*;

fn make(i: usize) -> Job {
    Job::new(Transfer::new(
        Node::Local(format!("data-{i}").into()),
        Node::Remote("studio".into(), format!("/item-{i}")),
        Kind::File,
    ))
}

#[test]
fn pause_only_waits_for_a_worker_when_one_is_running() {
    let mut job = make(0);
    assert!(job.pause());
    assert!(matches!(job.status, Status::Paused));
    assert!(!job.pause());
    assert!(!job.progress.pause.load(Relaxed));

    job.status = Status::Running;
    assert!(job.pause());
    assert!(matches!(job.status, Status::Running));
    assert!(job.progress.pause.load(Relaxed));

    job.status = Status::Paused; // The worker has now stopped.
    let hosts: Vec<_> = job.prepare_retry(&Pool::new(), &BTreeMap::new()).collect();
    assert_eq!(hosts, ["studio"]);
    assert!(matches!(job.status, Status::Waiting));
    assert!(!job.progress.pause.load(Relaxed));
}

#[test]
fn sending_a_tree_keeps_the_path_at_each_destination() -> Result<()> {
    use explorer::{Entry, folder::Mode};

    let from = Node::Remote("studio".into(), "/project".into());
    let mut folder = Folder::new(from.location());
    folder.loaded(
        Nav::Refresh,
        from.location(),
        vec![Entry::new("src", Kind::Folder)],
    );
    folder.set_mode(Mode::Tree);
    folder.unfold(0, true);
    folder.supply(
        from.location().child("src"),
        Ok(vec![Entry::new("main.rs", Kind::File)]),
    );
    folder.select(1, false, false);

    let targets = [
        Node::Local("backup".into()),
        Node::Remote("work".into(), "/app".into()),
    ];
    let tasks = selected_transfers(&from, &folder, &targets)?;
    assert_eq!(tasks.len(), targets.len());
    for (task, target) in tasks.iter().zip(&targets) {
        assert_eq!(task.from, from.descend("src/main.rs")?);
        assert_eq!(task.to, target.descend("src/main.rs")?);
        assert_eq!(task.under.as_ref(), Some(target));
    }
    Ok(())
}

#[test]
fn drops_back_into_the_parent_cancel_and_recursive_drops_reject_the_batch() -> Result<()> {
    let root = Node::Remote("studio".into(), "/project".into());
    let folder = root.child("src")?;
    let items = vec![
        (root.child("notes")?, Kind::File),
        (folder.clone(), Kind::Folder),
    ];
    for moving in [false, true] {
        let mut app = Model::for_test();
        app.drop_into(items.clone(), root.clone(), moving);
        assert!(app.jobs.is_empty() && app.notice.is_none());
        app.drop_into(items.clone(), folder.child("nested")?, moving);
        assert!(app.jobs.is_empty() && app.notice.is_some());
    }
    Ok(())
}

#[test]
fn invalid_names_reject_the_whole_batch() {
    let items = vec![
        (Node::Local("valid".into()), Kind::File),
        (Node::Local("/".into()), Kind::Folder),
    ];
    assert!(into_folder(items, Some(&Node::Local("backup".into()))).is_err());
}

#[test]
fn edits_and_removals_keep_worker_ids_groups_and_badges_current() {
    let mut list = Jobs::default();
    list.extend((0..201).map(make));
    for i in 0..201 {
        let mut job = list.edit(i).unwrap();
        job.status = match i % 5 {
            0 => Status::Done,
            1 => Status::Running,
            2 => Status::Failed("test".into()),
            3 => Status::Paused,
            _ => Status::Waiting,
        };
    }
    assert_eq!(list.running().len(), 40);
    // Pausing a transfer must leave a route to resume it in the rail.
    assert_eq!(list.badge(), 160);
    let old = list[1].task.id;
    {
        let mut job = list.edit(1).unwrap();
        job.task.id = fastrand::u64(..);
        job.status = Status::Done;
        job.task.to = Node::Remote("second".into(), "/copy".into());
    }
    assert!(list.find(old).is_none());
    list.retain(|job| !matches!(job.status, Status::Done));
    assert_eq!(list.badge(), 159);
    assert_eq!(list.running().len(), 39);
    for (i, j) in list.iter().enumerate() {
        assert_eq!(list.find(j.task.id).unwrap().0, i);
    }
    assert!(
        list.group(Group::Active).iter().eq(list
            .iter()
            .enumerate()
            .filter_map(|(i, j)| j.pending().then_some(i)))
    );
}

#[tokio::test]
async fn stale_waiting_checkpoint_recovers_only_a_verified_file_partial() -> Result<()> {
    use std::fs;
    let dir = tempfile::tempdir()?;
    let src = dir.path().join("source");
    let dst = dir.path().join("out");
    let engine = Engine {
        pool: Pool::new(),
        slots: Arc::new(Semaphore::new(1)),
    };
    let mut list = [Job::new(Transfer::new(
        Node::Local(src.clone()),
        Node::Local(dst.clone()),
        Kind::File,
    ))];
    restore(&mut list);
    let job = &list[0];
    assert!(matches!(job.status, Status::Paused));
    fs::write(&src, "complete")?;
    let Node::Local(part) = job.task.partial()? else {
        unreachable!()
    };
    fs::write(&part, "bad")?;
    // The destination may be gone and the staging name may have a new owner.
    job.task.discard_partial(&engine.pool).await?;
    assert_eq!(fs::read(&part)?, b"bad");
    assert!(job.task.run(engine.clone(), Arc::default()).await.is_err());
    assert!(!dst.exists());
    fs::write(&part, "comp")?;
    let progress = Arc::<Progress>::default();
    job.task.run(engine.clone(), progress.clone()).await?;
    assert_eq!(progress.reused.load(Relaxed), 4);
    assert_eq!(fs::read(&dst)?, b"complete");
    for path in [&src, &dst] {
        fs::remove_file(path)?;
        fs::create_dir(path)?;
    }
    fs::write(src.join("child"), "new")?;
    let error = job.task.run(engine, Arc::default()).await.unwrap_err();
    assert!(error.is::<Conflict>());
    assert!(!dst.join("child").exists());
    Ok(())
}

#[test]
fn snapshot_keeps_older_recoverable_jobs_and_skips_editor_copies() {
    let mut list = Jobs::default();
    for i in 0..525 {
        let mut job = make(i);
        job.status = if i % 17 == 0 {
            Status::Paused
        } else {
            Status::Done
        };
        if i % 7 == 0 {
            job.edit = Some(i as u64);
        }
        list.push(job);
    }
    list.edit(1).unwrap().status = Status::Waiting;
    list.edit(17).unwrap().status = Status::Canceled;
    let dropped = list[2].task.id;
    list.retain(|job| job.task.id != dropped);
    let mut expected: Vec<_> = list
        .iter()
        .rev()
        .filter(|j| j.edit.is_none())
        .enumerate()
        .filter_map(|(i, j)| (i < 200 || j.retained()).then_some(j.task.id))
        .collect();
    expected.reverse();
    assert!(list.snapshot().iter().map(|j| j.task.id).eq(expected));
}

#[test]
fn repeated_drops_stop_until_user_retries() {
    let mut job = make(0);
    let loss = anyhow::anyhow!("SSH closed");
    for attempt in 1..=3 {
        assert!(matches!(job.interrupted(&loss), Status::Waiting));
        assert_eq!(job.interruptions, attempt);
    }
    assert!(
        matches!(job.interrupted(&loss), Status::Failed(message) if message.contains("SSH closed"))
    );
    job.reset();
    assert_eq!(job.interruptions, 0);
    assert!(matches!(job.interrupted(&loss), Status::Waiting));
}

#[test]
fn snapshots_only_authorize_existing_folder_merges_after_creation_or_review() -> Result<()> {
    for started in [false, true] {
        let mut job = make(0);
        job.status = Status::Running;
        job.task.resume = true; // An untyped dropped path was first queued as a file.
        job.progress
            .source
            .set(engine::transfer::Stamp {
                kind: Kind::Folder,
                size: 0,
                modified: None,
                mode: None,
            })
            .unwrap();
        job.progress.folder_started.store(started, Relaxed);
        let mut saved = Jobs::from(vec![job]).snapshot();
        restore(&mut saved);
        assert_eq!(saved[0].task.kind, Kind::Folder);
        assert_eq!(saved[0].task.resume, started);
    }
    Ok(())
}

#[test]
fn running_upload_snapshot_preserves_confirmed_boundary_and_source() -> Result<()> {
    let mut job = make(0);
    job.status = Status::Running;
    let stamp = engine::transfer::Stamp {
        kind: Kind::File,
        size: 24576,
        modified: None,
        mode: None,
    };
    job.progress.source.set(stamp.clone()).unwrap();
    job.progress.striped.store(true, Relaxed);
    job.progress.bytes.store(8192, Relaxed);
    let json = serde_json::to_string(&Jobs::from(vec![job]).snapshot())?;
    let mut restored: Vec<Job> = serde_json::from_str(&json)?;
    restore(&mut restored);
    let job = &restored[0];
    assert!(matches!(job.status, Status::Paused));
    assert!(job.task.resume);
    assert!(job.task.publish_pending);
    assert_eq!(job.task.confirmed, Some(8192));
    assert_eq!(job.task.interrupted_source, Some(stamp));
    Ok(())
}

#[tokio::test]
async fn crash_after_copy_cannot_replay_source_removal() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let src = dir.path().join("source");
    let dst = dir.path().join("dest");
    std::fs::write(&src, "irreplaceable")?;
    let mut job = Job::new(Transfer::new(
        Node::Local(src.clone()),
        Node::Local(dst.clone()),
        Kind::File,
    ));
    job.status = Status::Running;
    job.moving = true;
    job.progress.prepare_move();
    let engine = Engine {
        pool: Pool::new(),
        slots: Arc::new(Semaphore::new(1)),
    };
    job.task.run(engine.clone(), job.progress.clone()).await?;
    let snapshot = serde_json::to_vec(&Jobs::from(vec![job]).snapshot())?;
    let mut jobs: Vec<Job> = serde_json::from_slice(&snapshot)?;
    restore(&mut jobs);
    let restored = &jobs[0];
    assert!(!restored.moving);
    assert!(
        restored
            .task
            .finish_move(&engine.pool, &restored.progress)
            .await
            .is_err()
    );
    assert_eq!(std::fs::read(src)?, std::fs::read(dst)?);
    Ok(())
}

#[test]
fn arrivals_are_bounded_cached_and_invalidated_by_routing_changes() {
    let root = Node::Remote("studio".into(), "/".into());
    let mut list = Jobs::default();
    list.extend((0..100).map(make));
    list.edit(95).unwrap().status = Status::Running;
    let first = list.incoming(&root, 3);
    assert_eq!(&*first, &[0, 1, 2, 95]);
    assert!(std::sync::Arc::ptr_eq(&first, &list.incoming(&root, 3)));
    list.edit(1).unwrap().task.to = Node::Remote("other".into(), "/file".into());
    assert_eq!(&*list.incoming(&root, 3), &[0, 2, 3, 95]);
    list.edit(95).unwrap().status = Status::Failed("interrupted".into());
    assert_eq!(&*list.incoming(&root, 3), &[0, 2, 3]);
    assert_eq!(list.group(Group::Failed).len(), 1);
    let dropped = list[95].task.id;
    list.retain(|job| job.task.id != dropped);
    assert_eq!(&*list.incoming(&root, 3), &[0, 2, 3]);
}

#[test]
fn retrying_a_move_that_never_started_only_copies() {
    let mut job = make(0);
    job.moving = true;
    job.status = Status::Canceled;
    job.reset();
    assert!(!job.moving);
}

#[test]
fn canceling_a_batch_discards_waiting_partials_and_signals_active_workers() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut app = Model::for_test();
    let mut waiting = make(0);
    waiting.task.to = Node::Local(dir.path().join("to"));
    waiting.task.resume = true;
    let Node::Local(part) = waiting.task.partial()? else {
        unreachable!()
    };
    std::fs::write(&part, "unfinished")?;
    let mut running = make(1);
    running.status = Status::Running;
    app.jobs = vec![waiting, running].into();
    app.batch(Batch::Cancel);
    assert!(matches!(app.jobs[0].status, Status::Canceled));
    assert!(!app.jobs[0].task.resume);
    assert!(matches!(app.jobs[1].status, Status::Running));
    assert!(app.jobs[1].progress.cancel.load(Relaxed));
    let deadline = Instant::now() + Duration::from_secs(3);
    while part.exists() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}
