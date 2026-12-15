//! Prepare a complete replacement next to the installation. Closing only needs
//! a local integrity check and a rename. Dropping an unfinished update discards it.
use anyhow::{Context, Result, ensure};
use same_file::Handle;
use sha2::{Digest, Sha256};
#[cfg(unix)]
use std::fs;
use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

/// Only an installed copy owns a path we can replace. In particular, never
/// try to find and update a different copy of a translocated Mac app.
pub(super) enum Target {
    Manual,
    MoveToApplications {
        source: PathBuf,
        state: super::Setup,
    },
    InPlace(Installation),
}

pub(super) struct Installation {
    path: PathBuf,
    original: Handle,
}

pub struct Prepared {
    _stage: TempDir,
    payload: PathBuf,
    checksum: [u8; 32],
}

impl Target {
    pub fn detect() -> Self {
        if !cfg!(feature = "self-update") || cfg!(any(test, debug_assertions)) {
            return Self::Manual;
        }
        let Some(path) = std::env::current_exe()
            .ok()
            .and_then(|exe| installation_path(&exe))
        else {
            return Self::Manual;
        };
        if cfg!(target_os = "macos")
            && super::setup::needs_move(&path, dirs::download_dir().as_deref())
        {
            return Self::MoveToApplications {
                source: path,
                state: super::Setup::Ready,
            };
        }
        match Handle::from_path(binary(&path)) {
            Ok(original) => Self::InPlace(Installation { path, original }),
            Err(_) => Self::Manual,
        }
    }
}

fn stage_error(kind: io::ErrorKind) -> &'static str {
    match kind {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
            "Free up space on the installation disk and try again."
        }
        io::ErrorKind::ReadOnlyFilesystem | io::ErrorKind::PermissionDenied
            if cfg!(target_os = "macos") =>
        {
            "The application folder isn’t writable. Quit Elsewhere and use Finder to install the latest release in ~/Applications."
        }
        io::ErrorKind::ReadOnlyFilesystem | io::ErrorKind::PermissionDenied => {
            "The application folder isn’t writable. Install the latest release manually."
        }
        _ => "Couldn’t create a temporary folder beside the app. Check the drive and try again.",
    }
}

pub(super) fn staging_dir(parent: &Path) -> io::Result<TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(".elsewhere-update-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    builder.tempdir_in(parent)
}

impl Installation {
    pub fn stage(&self) -> Result<TempDir> {
        staging_dir(self.path.parent().context("Missing application folder")?).map_err(|error| {
            let message = stage_error(error.kind());
            anyhow::Error::new(error).context(message)
        })
    }

    pub fn install(&self, prepared: Prepared) -> Result<PathBuf> {
        let exe = binary(&self.path);
        let incoming = binary(&prepared.payload);
        ensure!(
            incoming.symlink_metadata()?.is_file() && checksum(&incoming)? == prepared.checksum,
            "The downloaded update changed"
        );
        // Another Elsewhere window can finish updating first. Never overwrite
        // its newer installation with this window's older download.
        let original = self.original.as_file();
        original
            .try_lock()
            .context("Another update is in progress")?;
        let result = (|| {
            ensure!(
                Handle::from_path(&exe)? == self.original,
                "Elsewhere has already changed"
            );
            replace(&prepared.payload, &self.path)
        })();
        let _ = original.unlock();
        result?;
        #[cfg(windows)]
        {
            // The cleanup helper needs to copy the old executable after unlocking it.
            let _ = self_replace::self_delete_at(backup(&prepared.payload));
        }
        Ok(exe)
    }
}

pub(super) fn checksum(path: &Path) -> Result<[u8; 32]> {
    let mut hash = Sha256::new();
    io::copy(&mut File::open(path)?, &mut hash)?;
    Ok(hash.finalize().into())
}

impl Prepared {
    pub fn new(stage: TempDir, expected: [u8; 32]) -> Result<Self> {
        // Verify exactly what landed on disk before handing it to an unpacker.
        let archive = stage.path().join("download");
        ensure!(checksum(&archive)? == expected, "Update checksum mismatch");
        let payload = unpack(stage.path())?;
        let checksum = if payload == archive {
            expected
        } else {
            checksum(&binary(&payload))?
        };
        Ok(Self {
            _stage: stage,
            payload,
            checksum,
        })
    }
}

pub fn restart(exe: PathBuf) -> io::Result<()> {
    let mut command = Command::new(exe);
    #[cfg(target_os = "linux")]
    command
        .env_remove("APPIMAGE")
        .env_remove("APPDIR")
        .env_remove("ARGV0");
    command.spawn()?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn binary(path: &Path) -> PathBuf {
    path.to_owned()
}

#[cfg(target_os = "linux")]
fn installation_path(exe: &Path) -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("APPDIR")?);
    let image = PathBuf::from(std::env::var_os("APPIMAGE")?);
    // AppImage variables may be inherited from a different launcher.
    (dir.is_absolute()
        && image.is_absolute()
        && dir.join("usr/bin/elsewhere").canonicalize().ok()? == exe
        && image.symlink_metadata().ok()?.is_file()
        && check_appimage(&image).is_ok())
    .then_some(image)
}

#[cfg(target_os = "linux")]
fn check_appimage(path: &Path) -> Result<()> {
    use std::io::Read;
    let mut header = [0; 11];
    File::open(path)?.read_exact(&mut header)?;
    ensure!(
        &header[..4] == b"\x7fELF" && &header[8..] == b"AI\x02",
        "Invalid AppImage"
    );
    Ok(())
}

#[cfg(target_os = "linux")]
fn unpack(dir: &Path) -> Result<PathBuf> {
    let path = dir.join("download");
    check_appimage(&path)?;
    Ok(path)
}

#[cfg(target_os = "linux")]
fn replace(from: &Path, to: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = to.metadata()?.permissions().mode() & 0o755;
    fs::set_permissions(from, fs::Permissions::from_mode(mode))?;
    Ok(fs::rename(from, to)?)
}

#[cfg(windows)]
fn installation_path(exe: &Path) -> Option<PathBuf> {
    Some(exe.to_owned())
}

#[cfg(windows)]
fn unpack(dir: &Path) -> Result<PathBuf> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(File::open(dir.join("download"))?)?;
    let entry = archive.by_name("elsewhere.exe")?;
    let size = entry.size();
    ensure!(
        entry.is_file() && (1..=256 * 1024 * 1024).contains(&size),
        "Invalid Windows package"
    );
    let path = dir.join("elsewhere.exe");
    let mut file = File::create_new(&path)?;
    ensure!(
        io::copy(&mut entry.take(size + 1), &mut file)? == size,
        "Incomplete Windows package"
    );
    file.sync_all()?;
    Ok(path)
}

#[cfg(windows)]
fn backup(from: &Path) -> PathBuf {
    from.parent().unwrap().with_extension("previous.exe")
}

#[cfg(windows)]
fn replace(from: &Path, to: &Path) -> Result<()> {
    // A mapped .exe can be moved but cannot be overwritten or deleted yet.
    // Keep the old image outside the staging directory until publication succeeds.
    let backup = backup(from);
    renamore::rename_exclusive(to, &backup)?;
    if let Err(error) = renamore::rename_exclusive(from, to) {
        renamore::rename_exclusive(&backup, to)
            .with_context(|| format!("Original application saved at {}", backup.display()))?;
        return Err(error.into());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn installation_path(exe: &Path) -> Option<PathBuf> {
    let app = exe.ancestors().nth(3)?;
    (app.extension()? == "app" && binary(app) == exe).then(|| app.to_owned())
}

#[cfg(target_os = "macos")]
fn binary(app: &Path) -> PathBuf {
    app.join("Contents/MacOS/elsewhere")
}

#[cfg(target_os = "macos")]
fn unpack(dir: &Path) -> Result<PathBuf> {
    let ok = Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(dir.join("download"))
        .arg(dir)
        .status()?
        .success();
    let app = dir.join("Elsewhere.app");
    ensure!(ok && binary(&app).is_file(), "Invalid Mac package");
    Ok(app)
}

#[cfg(target_os = "macos")]
fn replace(from: &Path, to: &Path) -> Result<()> {
    use nix::libc;
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    super::setup::verify(from)?;
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: both C strings outlive the call. Swap the entire signed bundle
    // atomically, leaving the old bundle for TempDir to remove.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_SWAP) } != 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn installation_path(_: &Path) -> Option<PathBuf> {
    None
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn unpack(_: &Path) -> Result<PathBuf> {
    anyhow::bail!("Unsupported platform")
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn replace(_: &Path, _: &Path) -> Result<()> {
    anyhow::bail!("Unsupported platform")
}

#[test]
fn staging_errors_distinguish_capacity_from_permissions() {
    use io::ErrorKind::*;
    assert_eq!(stage_error(StorageFull), stage_error(QuotaExceeded));
    assert_eq!(
        stage_error(PermissionDenied),
        stage_error(ReadOnlyFilesystem)
    );
    assert_ne!(stage_error(StorageFull), stage_error(PermissionDenied));
    assert_ne!(stage_error(NotFound), stage_error(PermissionDenied));
}

// Exercise the actual packager and native filesystem on each release runner.
// Both installations are disposable copies, never the running test executable.
#[test]
#[ignore = "requires the local release package built by packaging/package.sh"]
fn replace_packaged_app() -> Result<()> {
    use std::{env::consts, fs};
    let name = super::release::asset_name(
        &env!("CARGO_PKG_VERSION").parse()?,
        consts::OS,
        consts::ARCH,
    );
    let package = Path::new("target/packages").join(name);
    let digest = checksum(&package)?;
    let root = tempfile::tempdir()?;
    let prepare = |stage: TempDir| -> Result<Prepared> {
        fs::copy(&package, stage.path().join("download"))?;
        Prepared::new(stage, digest)
    };
    let first = prepare(tempfile::tempdir_in(root.path())?)?;
    let path = root.path().join(first.payload.file_name().unwrap());
    #[cfg(target_os = "macos")]
    {
        super::setup::copy_app(&first.payload, root.path())?;
        assert!(first.payload.is_dir());
        assert!(super::setup::copy_app(&first.payload, root.path()).is_err());
    }
    #[cfg(not(target_os = "macos"))]
    fs::rename(&first.payload, &path)?;
    let original = Handle::from_path(binary(&path))?;
    let app = Installation { path, original };
    let exe = app.install(prepare(app.stage()?)?)?;
    assert_ne!(Handle::from_path(&exe)?, app.original);
    assert_eq!(checksum(&exe)?, first.checksum);
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::model::updates::{Update, Updates};
    use std::os::unix::fs::PermissionsExt;

    const IMAGE: &[u8] = b"\x7fELF\x02\x01\x01\0AI\x02new";
    const OLD: &[u8] = b"old version";

    fn installed(dir: &Path) -> Installation {
        let path = dir.join("Elsewhere.AppImage");
        fs::write(&path, OLD).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        Installation {
            original: Handle::from_path(&path).unwrap(),
            path,
        }
    }

    fn prepare(target: &Installation, bytes: &[u8], digest: [u8; 32]) -> Result<Prepared> {
        let stage = target.stage()?;
        fs::write(stage.path().join("download"), bytes)?;
        Prepared::new(stage, digest)
    }

    fn ready(target: &Installation) -> Prepared {
        prepare(target, IMAGE, Sha256::digest(IMAGE).into()).unwrap()
    }

    #[test]
    fn automatic_close_and_explicit_restart_share_one_install() {
        for (auto, restart) in [(true, false), (false, true), (true, true), (false, false)] {
            let dir = tempfile::tempdir().unwrap();
            let target = installed(dir.path());
            let path = target.path.clone();
            let mut updates = Updates {
                state: Update::Ready("1.0.0".parse().unwrap(), ready(&target)),
                changelog: Vec::new(),
                target: Target::InPlace(target),
                task: None,
                restart,
            };
            assert_eq!(fs::read(&path).unwrap(), OLD);
            let start = updates.install_on_close(auto).unwrap();
            assert_eq!(start.as_ref(), restart.then_some(&path));
            assert_eq!(
                fs::read(&path).unwrap(),
                if auto || restart { IMAGE } else { OLD }
            );
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o700);
            drop(updates);
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn checksum_failure_tampering_or_invalid_format_leaves_the_original_intact() {
        let dir = tempfile::tempdir().unwrap();
        let target = installed(dir.path());
        assert!(prepare(&target, IMAGE, [0; 32]).is_err());
        assert!(prepare(&target, OLD, Sha256::digest(OLD).into()).is_err());
        let update = ready(&target);
        fs::write(&update.payload, b"tampered").unwrap();
        assert!(target.install(update).is_err());
        assert_eq!(fs::read(&target.path).unwrap(), OLD);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_stale_window_cannot_replace_the_new_installation() {
        let dir = tempfile::tempdir().unwrap();
        let target = installed(dir.path());
        let stale = ready(&target);
        target.install(ready(&target)).unwrap();
        assert!(target.install(stale).is_err());
        assert_eq!(fs::read(target.path).unwrap(), IMAGE);
    }
}
