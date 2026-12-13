use super::Request;
use std::{ffi::OsString, path::PathBuf};

#[derive(Default)]
pub struct Launch {
    pub folder: Option<PathBuf>,
    pub remote: Option<String>,
    pub error: Option<String>,
}

impl Launch {
    pub fn read(mut args: impl Iterator<Item = OsString>) -> Self {
        let Some(first) = args.next() else {
            return Self::default();
        };
        if first == "--help" || first == "-h" {
            println!(
                "elsewhere [LOCAL_FOLDER] [ALIAS[:PATH] | sftp://USER@HOST[:PORT]/PATH]\n\n  elsewhere . studio:~/sites/atlas\n  elsewhere sftp://user@studio:2222/srv/data"
            );
            std::process::exit(0)
        }
        let mut launch = Self::default();
        let first = PathBuf::from(first);
        let remote = if let Some(second) = args.next() {
            launch.folder = Some(first);
            Some(second)
        } else if first.is_dir() || first.is_absolute() || first.starts_with(".") {
            launch.folder = Some(first);
            None
        } else {
            Some(first.into_os_string())
        };
        if let Some(dir) = &launch.folder
            && !dir.is_dir()
        {
            launch.error = Some(format!("Cannot open local folder {}", dir.display()));
            launch.folder = None;
        } else if args.next().is_some() {
            launch.error = Some("Expected one local folder and one remote destination.".into());
        } else if let Some(remote) = remote {
            let value = remote.to_string_lossy();
            match Request::parse(&value) {
                Ok(_) => launch.remote = Some(value.into_owned()),
                Err(err) => launch.error = Some(err.to_string()),
            }
        }
        launch
    }
}
#[test]
fn two_arguments_open_a_pair() {
    let start = Launch::read([".", "studio:~/project"].into_iter().map(OsString::from));
    assert_eq!(start.remote.as_deref(), Some("studio:~/project"));
    assert_eq!(start.folder, Some(".".into()));
}
