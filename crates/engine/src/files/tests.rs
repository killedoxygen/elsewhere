use super::*;

#[tokio::test]
async fn concurrent_renames_do_not_replace_each_other() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let folder = Location::Local(tmp.path().to_owned());
    std::fs::write(tmp.path().join("first"), "one")?;
    std::fs::write(tmp.path().join("second"), "two")?;
    let rename = |from: &str| edit(&folder, None, Edit::Rename(from.into(), "result".into()));
    let (first, second) = tokio::join!(rename("first"), rename("second"));
    assert_ne!(first.is_ok(), second.is_ok());
    let (contents, remaining) = if first.is_ok() {
        ("one", "second")
    } else {
        ("two", "first")
    };
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("result"))?,
        contents
    );
    assert!(tmp.path().join(remaining).exists());
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn trash_and_restore_do_not_overwrite_recreated_files() -> Result<()> {
    // The trash backend uses process-wide XDG paths. Run with a private
    // home so the test cannot see or touch the desktop user's bin.
    const WORK: &str = "ELSEWHERE_TEST_TRASH";
    let Some(path) = std::env::var_os(WORK) else {
        let home = tempfile::tempdir()?;
        let status = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "files::tests::trash_and_restore_do_not_overwrite_recreated_files",
            ])
            .env(WORK, home.path())
            .env("HOME", home.path())
            .env("XDG_DATA_HOME", home.path().join("data"))
            .status()?;
        assert!(status.success());
        return Ok(());
    };
    let dir = tempfile::tempdir_in(path)?;
    let path = dir.path().join("draft");
    std::fs::write(&path, "old")?;
    let old = bin::put(&path)?;
    assert!(!path.exists());
    std::fs::write(&path, "new")?;
    assert!(bin::restore(&old).is_err());
    assert_eq!(std::fs::read(&path)?, b"new");

    // Both receipts can have the same timestamp and original name.
    let mut batch = bin::put_many(&[dir.path().join("missing"), path.clone()]);
    let new = batch.pop().unwrap()?;
    assert!(batch.pop().unwrap().is_err());
    let items = bin::list()?;
    assert!(items.contains(&old) && items.contains(&new));
    bin::restore(&new)?;
    assert_eq!(std::fs::read(&path)?, b"new");
    std::fs::rename(&path, dir.path().join("aside"))?;
    bin::restore(&old)?;
    assert_eq!(std::fs::read(&path)?, b"old");
    std::fs::rename(&path, dir.path().join("original"))?;

    // The Trash filename is free for reuse. Never apply a stale Undo to it.
    std::os::unix::fs::symlink("missing", &path)?;
    let link = bin::put(&path)?;
    assert!(bin::restore(&old).is_err());
    std::os::unix::fs::symlink("other", &path)?;
    assert!(bin::restore(&link).is_err());
    std::fs::remove_file(&path)?;
    bin::restore(&link)?;
    assert_eq!(std::fs::read_link(path)?, Path::new("missing"));
    Ok(())
}

#[test]
#[cfg(unix)]
fn listings_distinguish_missing_targets_from_unknown() -> anyhow::Result<()> {
    use std::{
        fs,
        os::unix::fs::{MetadataExt, symlink},
    };
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    fs::create_dir(dir.join("inside"))?;
    symlink("inside", dir.join("valid"))?;
    symlink("gone", dir.join("missing"))?;
    let entries = super::read_local(dir, false)?;
    let details = |name: &str| entries.iter().find(|e| e.name == name).unwrap().details;
    assert_eq!(details("inside").owner, Some(dir.metadata()?.uid()));
    assert_eq!(details("inside").readable, Some(true));
    assert_eq!(details("valid").target_exists, Some(true));
    assert_eq!(details("missing").target_exists, Some(false));
    assert!(
        super::read_local(dir, true)?
            .iter()
            .all(|e| e.details.target_exists.is_none())
    );
    Ok(())
}
