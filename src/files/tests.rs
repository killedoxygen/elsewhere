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

#[test]
fn remote_components_are_posix_and_bounded() {
    let root = Location::Remote("/".into());
    assert!(root.validate_child("data:latest").is_ok());
    #[cfg(windows)]
    assert!(validate_name("data:latest").is_err());
    assert_eq!(root.parent(), None);
    let folder = root.child("é space");
    assert_eq!(folder.label(), "/é space");
    assert_eq!(folder.parent(), Some(root));
    for name in ["..", ".", "", "/tmp", "a/b", "f\0x"] {
        assert!(validate_name(name).is_err());
    }
}
