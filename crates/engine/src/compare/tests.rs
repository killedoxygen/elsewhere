use super::*;
use crate::transfer::{Conflict, Engine};
use anyhow::Result;
use std::{fs, sync::Arc};
use tempfile::TempDir;
use tokio::sync::Semaphore;

fn engine() -> Engine {
    Engine {
        pool: Pool::new(),
        slots: Arc::new(Semaphore::new(2)),
    }
}

const WITH_HIDDEN: Visibility = Visibility {
    left: true,
    right: true,
};

fn folders() -> Result<(TempDir, TempDir)> {
    Ok((tempfile::tempdir()?, tempfile::tempdir()?))
}

async fn compare(a: &TempDir, b: &TempDir, visibility: Visibility) -> Result<Plan> {
    scan(
        Node::Local(a.path().into()),
        Node::Local(b.path().into()),
        Pool::new(),
        visibility,
    )
    .await
}

async fn expect_conflict(task: &Transfer) -> Result<Conflict> {
    task.run(engine(), Arc::default())
        .await
        .unwrap_err()
        .downcast::<Conflict>()
}

#[tokio::test]
async fn comparison_counts_each_top_level_folder_once() -> Result<()> {
    let (a, b) = folders()?;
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
    let plan = compare(&a, &b, Visibility::default()).await?;
    assert_eq!(plan.roots.len(), 3);
    assert_eq!(plan.matching_roots, 2);
    assert_eq!(plan.rows.len(), 2);
    Ok(())
}

#[tokio::test]
async fn reviewed_rows_are_the_only_changes_in_either_direction() -> Result<()> {
    let (a, b) = folders()?;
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
    let mut plan = compare(&a, &b, Visibility::default()).await?;
    assert_eq!(plan.matching_roots, 1);
    assert_eq!(plan.rows.len(), 5);
    // A file that differs travels the way it was ticked from. Tick it from each side in turn.
    for change in &mut plan.rows {
        if change.relative == "new/deep/b" {
            change.source = None;
        }
        if change.difference == Difference::Modified {
            change.source = Some(Side::Right);
        }
    }
    assert_eq!(plan.jobs(Scope::From(Side::Right)).len(), 2);
    for change in &mut plan.rows {
        if change.difference == Difference::Modified {
            change.source = Some(Side::Left);
        }
    }
    let jobs = plan.jobs(Scope::From(Side::Left));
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
    let reverse = scan(plan.left, plan.right, Pool::new(), WITH_HIDDEN).await?;
    assert!(reverse.rows.iter().any(|r| r.relative == ".private"));
    for task in reverse.jobs(Scope::From(Side::Right)) {
        task.run(engine(), Arc::default()).await?;
    }
    assert_eq!(fs::read(left.join("other"))?, b"keep");
    Ok(())
}

#[tokio::test]
async fn both_versions_are_checked_after_review_even_for_same_size_edits() -> Result<()> {
    let (a, b) = folders()?;
    let left = a.path().join("note");
    let right = b.path().join("note");
    fs::write(&left, "from")?;
    fs::write(&right, "into")?;
    let mut plan = compare(&a, &b, Visibility::default()).await?;
    for change in &mut plan.rows {
        if change.difference == Difference::Modified {
            change.source = Some(Side::Left);
        }
    }
    let mut task = plan.jobs(Scope::From(Side::Left)).pop().unwrap();
    fs::write(&right, "edit")?;
    expect_conflict(&task).await?;
    assert_eq!(fs::read(&right)?, b"edit");
    let conflict = expect_conflict(&task).await?;
    task.resolve(&conflict, Policy::Replace);
    fs::write(&right, "another edit")?;
    expect_conflict(&task).await?;
    assert_eq!(fs::read(&right)?, b"another edit");
    let task = plan.jobs(Scope::From(Side::Left)).pop().unwrap();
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
    let (a, b) = folders()?;
    let other = tempfile::tempdir()?;
    fs::create_dir(a.path().join("dir"))?;
    fs::write(a.path().join("dir/file"), "copy")?;
    let plan = compare(&a, &b, WITH_HIDDEN).await?;
    std::os::unix::fs::symlink(other.path(), b.path().join("dir"))?;
    assert!(
        plan.jobs(Scope::From(Side::Left))[0]
            .run(engine(), Arc::default())
            .await
            .is_err()
    );
    assert!(!other.path().join("file").exists());
    Ok(())
}
