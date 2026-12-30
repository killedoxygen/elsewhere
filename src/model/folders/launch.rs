//! Opening what is on this computer: files in their default application, and programs
//! as programs. Everything here can block, so it runs off the UI thread.
use anyhow::Result;
#[cfg(unix)]
use anyhow::ensure;
use std::path::Path;

/// Whether a link stands for something to open rather than a folder to go into.
pub(super) fn leads_to_file(link: &Path) -> bool {
    std::fs::canonicalize(link).is_ok_and(|target| {
        target.is_file()
            || target.file_name().is_some_and(|name| {
                explorer::Entry::new(name.to_string_lossy(), explorer::Kind::Folder)
                    .is_application(true)
            })
    })
}

pub(super) fn open(path: &Path) -> Result<()> {
    #[cfg(target_os = "linux")]
    if path.is_file() {
        if let Some(kind) = crate::model::Model::file_type(path)
            && let Some(app) = gio::AppInfo::default_for_type(&kind, false)
        {
            use gio::prelude::AppInfoExt;
            app.launch(&[gio::File::for_path(path)], gio::AppLaunchContext::NONE)?;
            return Ok(());
        }
        // Desktops have no association for programs, so they have to be started here.
        if let Some(program) = linux::Program::read(path) {
            return program.start(path);
        }
    }
    Ok(open::that(path)?)
}

/// Run a program or a script where its output can be read.
#[cfg(target_os = "macos")]
pub(super) fn in_terminal(path: &Path) -> Result<()> {
    let status = std::process::Command::new("/usr/bin/open")
        .args(["-a", "Terminal"])
        .arg(path)
        .status()?;
    ensure!(status.success(), "Terminal could not run it.");
    Ok(())
}

#[cfg(target_os = "linux")]
pub(super) use linux::in_terminal;

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::{
        fs::File,
        io::{ErrorKind, Read},
        os::unix::{fs::PermissionsExt, process::CommandExt},
        process::{Command, Stdio},
        time::{Duration, Instant},
    };

    /// Terminals and what each wants before a command and its arguments. The first two
    /// follow the user's own choice.
    const TERMINALS: [(&str, &[&str]); 12] = [
        ("xdg-terminal-exec", &[]),
        ("x-terminal-emulator", &["-e"]),
        ("ptyxis", &["--"]),
        ("kgx", &["--"]),
        ("gnome-terminal", &["--"]),
        ("konsole", &["-e"]),
        ("xfce4-terminal", &["-x"]),
        ("ghostty", &["-e"]),
        ("kitty", &[]),
        ("alacritty", &["-e"]),
        ("foot", &[]),
        ("xterm", &["-e"]),
    ];

    /// Leave a shell behind, or the window would close over the program's last words.
    const SESSION: &str = r#"cd -- "${0%/*}/"; "$0"; exec "${SHELL:-sh}""#;

    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum Program {
        /// A desktop application in one file.
        AppImage,
        Native,
    }

    impl Program {
        /// Never treat a file that is named as something else, such as a picture or a
        /// shared library, as a program because of what is inside it.
        pub fn read(path: &Path) -> Option<Self> {
            let named = crate::model::Model::file_type(path).is_none_or(|kind| {
                kind == "application/octet-stream"
                    || gio::content_type_is_a(&kind, "application/x-executable")
            });
            let mut head = [0; 10];
            if !named || File::open(path).ok()?.read_exact(&mut head).is_err() {
                return None;
            }
            head.starts_with(b"\x7fELF")
                .then_some(if &head[8..] == b"AI" {
                    Self::AppImage
                } else {
                    Self::Native
                })
        }

        pub fn start(self, path: &Path) -> Result<()> {
            ensure!(
                path.metadata()?.permissions().mode() & 0o111 != 0,
                "It isn’t allowed to run. Tick Run in its info, then open it again."
            );
            match self {
                Self::AppImage => {
                    let mut command = Command::new(path);
                    if let Some(folder) = path.parent() {
                        command.current_dir(folder);
                    }
                    settle(command)?;
                    Ok(())
                }
                Self::Native => in_terminal(path),
            }
        }
    }

    pub fn in_terminal(path: &Path) -> Result<()> {
        for (terminal, before) in TERMINALS {
            let mut command = Command::new(terminal);
            command.args(before).args(["sh", "-c", SESSION]).arg(path);
            if settle(command)? {
                return Ok(());
            }
        }
        anyhow::bail!("No terminal was found to run it in.")
    }

    /// Start something that outlives this window, and stay to hear if it fails at once.
    /// False when there is no such command.
    fn settle(mut command: Command) -> Result<bool> {
        let started = Instant::now();
        let child = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn();
        let mut child = match child {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
            other => other?,
        };
        let status = child.wait()?;
        ensure!(
            status.success() || started.elapsed() > Duration::from_secs(3),
            "It stopped right away. Choose Run in Terminal to see why."
        );
        Ok(true)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn programs_are_told_by_contents_and_name() -> Result<()> {
            let dir = tempfile::tempdir()?;
            let write = |name: &str, bytes: &[u8]| {
                let path = dir.path().join(name);
                std::fs::write(&path, bytes).map(|()| path)
            };
            let elf = b"\x7fELF\x02\x01\x01\0\0\0\0\0";
            let image = b"\x7fELF\x02\x01\x01\0AI\x02\0";
            assert_eq!(Program::read(&write("tool", elf)?), Some(Program::Native));
            assert_eq!(
                Program::read(&write("Editor", image)?),
                Some(Program::AppImage)
            );
            for (name, bytes) in [
                ("photo.png", &elf[..]),
                ("notes.txt", elf),
                ("libtool.so", elf),
                ("script", b"#!/bin/sh\necho hello\n"),
                ("short", b"\x7fELF"),
            ] {
                assert_eq!(Program::read(&write(name, bytes)?), None, "{name}");
            }
            // A download arrives without permission to run, and says so.
            let error = Program::Native.start(&write("download", elf)?).unwrap_err();
            assert!(error.to_string().contains("allowed to run"));
            Ok(())
        }

        #[test]
        fn a_link_to_a_file_is_opened_and_one_to_a_folder_is_entered() -> Result<()> {
            let dir = tempfile::tempdir()?;
            let link = |name: &str, target: &str| {
                let path = dir.path().join(name);
                std::os::unix::fs::symlink(target, &path).map(|()| path)
            };
            std::fs::write(dir.path().join("tool"), "")?;
            assert!(leads_to_file(&link("to-file", "tool")?));
            assert!(!leads_to_file(&link("to-folder", ".")?));
            assert!(!leads_to_file(&link("broken", "missing")?));
            Ok(())
        }
    }
}
