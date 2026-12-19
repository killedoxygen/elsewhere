use super::*;
use crate::model::Status;
use engine::{
    book::Pair,
    transfer::{Node, Transfer},
};
use explorer::Kind;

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
        ..Default::default()
    })?;
    let mut book = Book::default();
    book.pin(pair("A"));
    first.save(Snapshot {
        book: Some(book),
        jobs: Some(vec![a.clone()]),
        ..Default::default()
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
        ..Default::default()
    })?;
    other.save(Snapshot {
        book: Some(Book::default()),
        jobs: Some(vec![job("ignored")]),
        ..Default::default()
    })?;
    let book: Book = store::read(&dir.path().join("places.json"))?;
    assert!(book.private);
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

#[test]
#[ignore = "performance measurement"]
fn history_save() {
    use std::{fs, time::Instant};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("transfers.json");
    let jobs = (0..5000)
        .map(|i| {
            Job::new(Transfer::new(
                Node::Local(format!("Projects/site/{i}.jpg").into()),
                Node::Remote("studio".into(), format!("/var/www/site/{i}.jpg")),
                Kind::File,
            ))
        })
        .collect::<Vec<_>>();
    let mut samples = [0.; 5];
    for t in &mut samples {
        let start = Instant::now();
        engine::store::write(&path, &jobs).unwrap();
        *t = start.elapsed().as_secs_f64() * 1000.;
        let saved: Vec<Job> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert!(
            saved
                .iter()
                .map(|j| j.task.id)
                .eq(jobs.iter().map(|j| j.task.id))
        );
    }
    samples.sort_by(f64::total_cmp);
    println!("5k jobs save median {:.3} ms", samples[2]);
}

#[test]
fn secondary_windows_cannot_replace_the_first_windows_tabs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("tabs.json");
    let (mut owner, _) = Session::open(dir.path().into())?;
    let (mut second, _) = Session::open(dir.path().into())?;
    let save = || Snapshot {
        tabs: TabChange::Save(Tabs::default()),
        ..Default::default()
    };
    second.save(save())?;
    assert!(!path.exists());
    owner.save(save())?;
    assert_eq!(store::read::<Tabs>(&path)?, Tabs::default());
    owner.save(Snapshot {
        clear: true,
        ..save()
    })?;
    assert!(!path.exists());
    owner.save(save())?;
    second.save(Snapshot {
        book: Some(Book {
            private: true,
            ..Default::default()
        }),
        ..Default::default()
    })?;
    owner.save(save())?;
    assert!(!path.exists());
    Ok(())
}
