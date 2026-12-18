//! What the command line asked the window to open.
use engine::address::Request;
use std::{ffi::OsString, path::PathBuf};

// fuser takes its helper path from the environment, including at teardown.
// Re-exec the same image once on Wayland to supply it without mutating the
// running process's environment. If exec fails the two-drag fallback works.
#[cfg(target_os = "linux")]
pub fn pin_fuse_helper() {
    use std::{env, os::unix::process::CommandExt, process::Command};
    if env::var_os("FUSERMOUNT_PATH").is_some()
        || (env::var_os("WAYLAND_DISPLAY").is_none() && env::var_os("WAYLAND_SOCKET").is_none())
    {
        return;
    }
    let mut args = env::args_os();
    let error = Command::new("/proc/self/exe")
        .arg0(args.next().unwrap_or_default())
        .args(args)
        .env("FUSERMOUNT_PATH", "/usr/bin/fusermount3")
        .exec();
    eprintln!("Could not pin the FUSE helper: {error}");
}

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
