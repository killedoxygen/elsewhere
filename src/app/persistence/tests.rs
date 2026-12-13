use super::*;
use crate::{
    app::Status,
    files::Kind,
    transfer::{Node, Transfer},
    workspace::Pair,
};

fn job(name: &str) -> Job {
    Job::new(Transfer::new(
        Node::Local(name.into()),
        Node::Remote("studio".into(), name.into()),
        Kind::File,
    ))
}

fn pair(name: &str) -> Pair {
    Pair {
        name: name.into(),
        host: "studio".into(),
        local: "local".into(),
        remote: name.into(),
    }
}

#[test]
fn simultaneous_windows_preserve_queues_and_never_resume_a_live_transfer() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let open = || Session::open(dir.path().to_owned());
    let (mut first, _) = open()?;
    let mut a = job("one");
    a.status = Status::Running;
    first.save(Snapshot {
        jobs: Some(vec![a.clone()]),
        ..Default::default()
    })?;
    let (mut second, restored) = open()?;
    assert!(restored.is_empty());
    let b = job("two");
    let mut other = Book::default();
    other.pin(pair("B"));
    second.save(Snapshot {
        book: Some(other.clone()),
        jobs: Some(vec![b.clone()]),
        clear: false,
    })?;
    let mut book = Book::default();
    book.pin(pair("A"));
    first.save(Snapshot {
        book: Some(book),
        jobs: Some(vec![a.clone()]),
        clear: false,
    })?;
    drop(first);
    assert!(open()?.1.is_empty());
    drop(second);
    let (again, jobs) = open()?;
    assert_eq!(again.previous.pairs, [pair("A"), pair("B")]);
    assert_eq!(jobs.len(), 2);
    assert!(jobs.iter().all(|j| matches!(j.status, Status::Paused)));
    assert!(jobs.iter().any(|j| j.task.id == a.task.id && j.task.resume));
    assert!(jobs.iter().any(|j| j.task.id == b.task.id));
    Ok(())
}

#[test]
fn a_stale_window_cannot_turn_history_back_on() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut first, _) = Session::open(dir.path().into())?;
    let (mut other, _) = Session::open(dir.path().into())?;
    first.save(Snapshot {
        book: Some(Book {
            private: true,
            ..Default::default()
        }),
        jobs: Some(vec![]),
        clear: true,
    })?;
    let mut book = Book::default();
    book.remember(pair("ignored"));
    other.save(Snapshot {
        book: Some(book),
        jobs: Some(vec![job("ignored")]),
        clear: false,
    })?;
    let book: Book = store::read(&dir.path().join("places.json"))?;
    assert!(book.private && book.recent.is_empty());
    assert!(store::read::<Vec<Job>>(&dir.path().join("transfers.json"))?.is_empty());
    Ok(())
}

#[test]
fn damaged_history_is_preserved_instead_of_overwritten() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("transfers.json");
    std::fs::write(&path, "[{")?;
    assert!(Session::open(dir.path().into()).is_err());
    assert_eq!(std::fs::read_to_string(path)?, "[{");
    Ok(())
}

#[test]
fn cleared_completed_jobs_stay_gone_across_later_saves() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut owner, _) = Session::open(dir.path().into())?;
    let (mut other, _) = Session::open(dir.path().into())?;
    let mut done = job("done");
    done.status = Status::Done;
    let active = job("active");
    let snapshot = || Snapshot {
        jobs: Some(vec![done.clone(), active.clone()]),
        ..Default::default()
    };
    owner.save(snapshot())?;
    other.save(Snapshot {
        jobs: Some(vec![]),
        clear: true,
        ..Default::default()
    })?;
    owner.save(snapshot())?;
    owner.save(snapshot())?;
    let saved: Vec<Job> = store::read(&dir.path().join("transfers.json"))?;
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].task.id, active.task.id);
    Ok(())
}
