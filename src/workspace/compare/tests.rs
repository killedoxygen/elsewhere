use super::*;
use crate::transfer::{Conflict, Engine};
use anyhow::Result;
use std::{fs, sync::Arc};
use tokio::sync::Semaphore;

fn engine() -> Engine {
    Engine {
        pool: Pool::new(),
        slots: Arc::new(Semaphore::new(2)),
    }
}

#[tokio::test]
async fn comparison_counts_each_top_level_folder_once() -> Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    for folder in [a.path(), b.path()] {
        fs::create_dir(folder.join("empty"))?;
        fs::create_dir(folder.join("same"))?;
        fs::create_dir(folder.join("changed"))?;
        for name in ["one", "two", "three"] {
            fs::write(folder.join("same").join(name), name)?;
            fs::write(folder.join("changed").join(name), name)?;
        }
    }
    fs::write(a.path().join("changed/one"), "other")?;
    fs::write(a.path().join("changed/two"), "other")?;
    let plan = scan(
        Node::Local(a.path().into()),
        Node::Local(b.path().into()),
        Pool::new(),
        Visibility::default(),
    )
    .await?;
    assert_eq!(plan.roots.len(), 3);
    assert_eq!(plan.matching_roots, 2);
    assert_eq!(plan.rows.len(), 2);
    Ok(())
}

#[tokio::test]
async fn reviewed_rows_are_the_only_changes_in_either_direction() -> Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let left = a.path();
    let right = b.path();
    fs::create_dir_all(left.join("new/deep"))?;
    fs::create_dir_all(left.join("empty"))?;
    for (name, data) in [
        ("same", "abc"),
        ("changed", "ABC"),
        ("new/deep/a", "a"),
        ("new/deep/b", "b"),
        (".private", "hidden"),
    ] {
        fs::write(left.join(name), data)?;
    }
    for (name, data) in [("same", "abc"), ("changed", "xyz"), ("other", "keep")] {
        fs::write(right.join(name), data)?;
    }
    let mut plan = scan(
        Node::Local(left.into()),
        Node::Local(right.into()),
        Pool::new(),
        Visibility::default(),
    )
    .await?;
    assert_eq!(plan.matching_roots, 1);
    assert_eq!(plan.rows.len(), 5);
    // A file that differs travels the way it was ticked from. Tick it from each side in turn.
    for change in &mut plan.rows {
        if change.relative == "new/deep/b" {
            change.source = None;
        }
        if change.difference == Difference::Modified {
            change.source = Some(Side::Remote);
        }
    }
    assert_eq!(plan.jobs(Scope::From(Side::Remote)).len(), 2);
    for change in &mut plan.rows {
        if change.difference == Difference::Modified {
            change.source = Some(Side::Local);
        }
    }
    let jobs = plan.jobs(Scope::From(Side::Local));
    assert_eq!(jobs.len(), 3);
    fs::write(left.join("new/unreviewed"), "surprise")?;
    for task in jobs {
        task.run(engine(), Arc::default()).await?;
    }
    assert_eq!(fs::read(right.join("changed"))?, b"ABC");
    assert_eq!(fs::read(right.join("other"))?, b"keep");
    assert_eq!(fs::read(right.join("new/deep/a"))?, b"a");
    assert!(right.join("empty").is_dir());
    for name in [".private", "new/unreviewed", "new/deep/b"] {
        assert!(!right.join(name).exists());
    }
    let reverse = scan(
        plan.local,
        plan.remote,
        Pool::new(),
        Visibility {
            local: true,
            remote: true,
        },
    )
    .await?;
    assert!(reverse.rows.iter().any(|r| r.relative == ".private"));
    for task in reverse.jobs(Scope::From(Side::Remote)) {
        task.run(engine(), Arc::default()).await?;
    }
    assert_eq!(fs::read(left.join("other"))?, b"keep");
    Ok(())
}

#[tokio::test]
async fn both_versions_are_checked_after_review_even_for_same_size_edits() -> Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let left = a.path().join("note");
    let right = b.path().join("note");
    fs::write(&left, "from")?;
    fs::write(&right, "into")?;
    let mut plan = scan(
        Node::Local(a.path().into()),
        Node::Local(b.path().into()),
        Pool::new(),
        Visibility::default(),
    )
    .await?;
    for change in &mut plan.rows {
        if change.difference == Difference::Modified {
            change.source = Some(Side::Local);
        }
    }
    let mut task = plan.jobs(Scope::From(Side::Local)).pop().unwrap();
    fs::write(&right, "edit")?;
    assert!(
        task.run(engine(), Arc::default())
            .await
            .unwrap_err()
            .is::<Conflict>()
    );
    assert_eq!(fs::read(&right)?, b"edit");
    let conflict = task
        .run(engine(), Arc::default())
        .await
        .unwrap_err()
        .downcast::<Conflict>()?;
    task.resolve(&conflict, Policy::Replace);
    fs::write(&right, "another edit")?;
    assert!(
        task.run(engine(), Arc::default())
            .await
            .unwrap_err()
            .is::<Conflict>()
    );
    assert_eq!(fs::read(&right)?, b"another edit");
    let task = plan.jobs(Scope::From(Side::Local)).pop().unwrap();
    fs::write(&right, "into")?;
    fs::write(&left, "more")?;
    assert!(task.run(engine(), Arc::default()).await.is_err());
    assert_eq!(fs::read(&right)?, b"into");
    assert_eq!(fs::read_dir(b.path())?.count(), 1);
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn a_directory_changed_to_a_link_is_not_followed() -> Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let other = tempfile::tempdir()?;
    fs::create_dir(a.path().join("dir"))?;
    fs::write(a.path().join("dir/file"), "copy")?;
    let plan = scan(
        Node::Local(a.path().into()),
        Node::Local(b.path().into()),
        Pool::new(),
        Visibility {
            local: true,
            remote: true,
        },
    )
    .await?;
    std::os::unix::fs::symlink(other.path(), b.path().join("dir"))?;
    assert!(
        plan.jobs(Scope::From(Side::Local))[0]
            .run(engine(), Arc::default())
            .await
            .is_err()
    );
    assert!(!other.path().join("file").exists());
    Ok(())
}
