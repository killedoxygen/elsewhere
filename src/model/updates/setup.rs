//! A first installation copies the running Mac bundle once. It never replaces
//! an existing copy, even when another window finishes at the same time.
use super::{Event, Model, Target, Updates, install};
use anyhow::{Context, Result, ensure};
use std::{io, path::Path, process::Command};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Setup {
    Ready,
    Copying,
    Installed,
    Exists,
    Failed(&'static str),
    Invalid,
}

impl Updates {
    pub fn setup(&self) -> Option<Setup> {
        match self.target {
            Target::MoveToApplications { state, .. } => Some(state),
            _ => None,
        }
    }

    pub(in crate::model) fn finish_setup(&mut self, result: Setup) {
        if let Target::MoveToApplications { state, .. } = &mut self.target {
            *state = result;
        }
    }
}

impl Model {
    pub fn install_mac_app(&mut self) {
        let Target::MoveToApplications { source, state } = &mut self.updates.target else {
            return;
        };
        if self.quitting || *state != Setup::Ready {
            return;
        }
        *state = Setup::Copying;
        let source = source.clone();
        let send = self.send.clone();
        self.runtime.spawn_blocking(move || {
            let result = match copy_app(&source, Path::new("/Applications")) {
                Ok(()) => Setup::Installed,
                Err(error) => match error.downcast_ref::<io::Error>().map(io::Error::kind) {
                    Some(io::ErrorKind::AlreadyExists) => Setup::Exists,
                    Some(io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded) =>
                        Setup::Failed("Free up space on this Mac, then install Elsewhere in Finder."),
                    Some(io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem) =>
                        Setup::Failed("Use Finder to install Elsewhere in an Applications folder you can write to."),
                    _ => Setup::Invalid,
                },
            };
            send.send(Event::MacSetup(result));
        });
    }
}

pub(super) fn verify(app: &Path) -> Result<()> {
    ensure!(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(app)
            .status()?
            .success(),
        "Invalid Mac application signature"
    );
    Ok(())
}

pub(super) fn copy_app(source: &Path, applications: &Path) -> Result<()> {
    install_once(applications, |staged| {
        let binary = Path::new("Contents/MacOS/elsewhere");
        let original = install::checksum(&source.join(binary))?;
        // Preserve the download's quarantine metadata. The user opens the
        // installed copy normally in Finder, with the usual macOS checks.
        ensure!(
            Command::new("/usr/bin/ditto")
                .args(["--rsrc", "--extattr", "--qtn"])
                .arg(source)
                .arg(staged)
                .status()?
                .success(),
            "Couldn’t copy the application bundle"
        );
        ensure!(
            staged.join(binary).symlink_metadata()?.is_file()
                && install::checksum(&staged.join(binary))? == original,
            "Source application changed"
        );
        verify(staged)
    })
}

fn install_once(applications: &Path, prepare: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let destination = applications.join("Elsewhere.app");
    if destination.try_exists()? {
        return Err(io::Error::from(io::ErrorKind::AlreadyExists).into());
    }
    let stage = install::staging_dir(applications)?;
    let bundle = stage.path().join("Elsewhere.app");
    prepare(&bundle)?;
    renamore::rename_exclusive(&bundle, &destination).context("Couldn’t install Elsewhere")
}

pub(super) fn needs_move(app: &Path, downloads: Option<&Path>) -> bool {
    if downloads.is_some_and(|dir| app.starts_with(dir)) {
        return true;
    }
    if (app.starts_with("/private/var/folders") || app.starts_with("/var/folders"))
        && app.iter().any(|part| part == "AppTranslocation")
    {
        return true;
    }
    // Finder adds a number if another copy of the image is already mounted.
    // Other volumes may be writable, permanent installations.
    app.strip_prefix("/Volumes")
        .ok()
        .and_then(|path| path.iter().next()?.to_str())
        .is_some_and(|name| {
            name == "Install Elsewhere"
                || name
                    .strip_prefix("Install Elsewhere ")
                    .is_some_and(|suffix| suffix.parse::<u32>().is_ok())
        })
}

#[test]
fn temporary_mac_copies_need_installation_but_custom_folders_can_update() {
    let downloads = Some(Path::new("/Users/me/Downloads"));
    for path in [
        "/Users/me/Downloads/Elsewhere.app",
        "/Users/me/Downloads/extracted/Elsewhere.app",
        "/private/var/folders/ab/cd/T/AppTranslocation/uuid/d/Elsewhere.app",
        "/var/folders/ab/cd/T/AppTranslocation/uuid/d/Elsewhere.app",
        "/Volumes/Install Elsewhere/Elsewhere.app",
        "/Volumes/Install Elsewhere 2/Elsewhere.app",
    ] {
        assert!(needs_move(Path::new(path), downloads), "{path}");
    }
    for path in [
        "/Applications/Elsewhere.app",
        "/Users/me/Applications/Elsewhere.app",
        "/Users/me/Downloads Archive/Elsewhere.app",
        "/Volumes/Work/Applications/Elsewhere.app",
        "/Volumes/Install Elsewhere Work/Elsewhere.app",
        "/private/var/folders/ab/cd/T/Elsewhere.app",
    ] {
        assert!(!needs_move(Path::new(path), downloads), "{path}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn install_is_atomic_and_never_replaces_an_existing_copy() -> Result<()> {
        let root = tempfile::tempdir()?;
        let apps = root.path();
        let destination = apps.join("Elsewhere.app");
        let prepare = |path: &Path| -> Result<()> {
            fs::create_dir(path)?;
            fs::write(path.join("binary"), b"new")?;
            Ok(())
        };
        assert!(
            install_once(apps, |path| {
                prepare(path)?;
                anyhow::bail!("signature check failed")
            })
            .is_err()
        );
        assert_eq!(fs::read_dir(apps)?.count(), 0);
        assert!(
            install_once(apps, |path| {
                prepare(path)?;
                fs::create_dir(&destination)?;
                Ok(())
            })
            .is_err()
        );
        assert!(destination.is_dir());
        assert!(!destination.join("binary").exists());
        fs::remove_dir(&destination)?;
        install_once(apps, prepare)?;
        assert_eq!(fs::read(destination.join("binary"))?, b"new");
        assert!(install_once(apps, |_| panic!("already installed")).is_err());
        assert_eq!(fs::read_dir(apps)?.count(), 1);
        Ok(())
    }
}
