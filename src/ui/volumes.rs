//! Mounted drives. One background scan at a time, with no redraw on an idle desktop.
use super::*;
use engine::transfer::Node;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command,
};
use words::places::Place;

#[derive(Clone, PartialEq, Eq)]
struct Drive {
    root: PathBuf,
    device: OsString,
    removable: bool,
}

pub(super) struct Volumes {
    drives: Vec<Drive>,
    pub(super) ejecting: Option<PathBuf>,
    task: Task<()>,
}

impl Volumes {
    pub fn new(cx: &Context<Desktop>) -> Self {
        Self {
            drives: Vec::new(),
            ejecting: None,
            task: monitor(None, cx),
        }
    }

    /// One list for the sidebar, the folder menu and the picker. A pinned
    /// drive keeps its own position and still offers the eject button.
    pub fn include(&self, mut places: Vec<Place>) -> Vec<Place> {
        for drive in &self.drives {
            let node = Node::Local(drive.root.clone());
            if !places.iter().any(|p| p.node == node) {
                places.push(Place::new(drive.name(), Icon::Drive, node));
            }
        }
        places
    }
}

fn mounted() -> Vec<Drive> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut list = Vec::new();
    for disk in disks.list() {
        let root = disk.mount_point();
        let device = disk.name().to_owned();
        let removable = disk.is_removable();
        // Filesystem (or the home drive) is already a built-in shortcut.
        #[cfg(windows)]
        if dirs::home_dir().is_some_and(|p| p.starts_with(root)) {
            continue;
        }
        #[cfg(target_os = "macos")]
        if !root.starts_with("/Volumes") {
            continue;
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        if !visible(root, removable) {
            continue;
        }
        list.push(Drive {
            root: root.into(),
            device,
            removable,
        });
    }
    list.sort_by(|a, b| a.root.cmp(&b.root));
    list.dedup_by(|a, b| a.root == b.root);
    list
}

#[cfg(all(unix, not(target_os = "macos")))]
fn visible(root: &Path, removable: bool) -> bool {
    root.parent().is_some()
        && (removable
            || ["/run/media", "/media", "/mnt"]
                .iter()
                .any(|dir| root.starts_with(dir)))
}

impl Drive {
    fn name(&self) -> String {
        #[cfg(windows)]
        if !self.device.is_empty() {
            return format!(
                "{} ({})",
                self.device.to_string_lossy(),
                self.root.display()
            );
        }
        self.root
            .file_name()
            .unwrap_or(self.root.as_os_str())
            .to_string_lossy()
            .into_owned()
    }
}

// Recheck the device before ejecting. A new drive can take the same mount point.
fn scan(request: Option<Drive>) -> (Vec<Drive>, Option<String>) {
    let mut drives = mounted();
    let message = request.map(|drive| {
        let name = drive.name();
        if !drive.removable || !drives.contains(&drive) {
            return format!("{name} changed or was disconnected. Check the drive and try again.");
        }
        let result = eject(&drive.root);
        drives = mounted();
        match result {
            Ok(out) if out.status.success() && !drives.iter().any(|d| d.root == drive.root) => {
                format!("Ejected {name}")
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                format!("Eject is unavailable. Use the system file manager to eject {name}.")
            }
            _ => format!("Couldn’t eject {name}. Close open files on the drive and try again."),
        }
    });
    (drives, message)
}

// Ask the system to handle busy files and flush writes. Never force a dismount.
fn eject(root: &Path) -> std::io::Result<std::process::Output> {
    #[cfg(target_os = "macos")]
    return Command::new("/usr/sbin/diskutil")
        .arg("eject")
        .arg(root)
        .output();
    #[cfg(all(unix, not(target_os = "macos")))]
    return Command::new("gio")
        .args(["mount", "--eject"])
        .arg(root)
        .output();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Explorer's Eject verb is asynchronous. Give it time to release the drive.
        Command::new("powershell.exe").creation_flags(0x08000000)
            .env("ELSEWHERE_VOLUME", root)
            .args(["-NoProfile", "-NonInteractive", "-Command", r#"
                $ErrorActionPreference = 'Stop'
                $d = $env:ELSEWHERE_VOLUME
                (New-Object -ComObject Shell.Application).NameSpace(17).ParseName($d).InvokeVerb('Eject')
                for ($i=0; $i -lt 40 -and [IO.DriveInfo]::new($d).IsReady; $i++) { Start-Sleep -Milliseconds 125 }
            "#]).output()
    }
}

// Replacing this task on eject prevents a slow scan from reinstating stale drives.
fn monitor(mut eject: Option<Drive>, cx: &Context<Desktop>) -> Task<()> {
    cx.spawn(async move |entity, cx| {
        if eject.is_some() {
            // Let the folder watcher release its handle before asking the OS.
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
        }
        loop {
            let request = eject.take();
            let (drives, notice) = cx.background_spawn(async move { scan(request) }).await;
            let updated = entity.update(cx, |d, cx| {
                if drives != d.volumes.drives || notice.is_some() {
                    d.update_volumes(drives, notice);
                    cx.notify();
                }
            });
            if updated.is_err() {
                break;
            }
            cx.background_executor().timer(Duration::from_secs(5)).await;
        }
    })
}

impl Desktop {
    fn update_volumes(&mut self, drives: Vec<Drive>, notice: Option<String>) {
        let previous = std::mem::replace(&mut self.volumes.drives, drives);
        for drive in previous {
            if !self.volumes.drives.contains(&drive) {
                let active = self.app.node(self.shown());
                if matches!(active, Some(Node::Local(p)) if p.starts_with(&drive.root)) {
                    self.close_fields();
                }
                self.app.volume_removed(&drive.root);
            }
        }
        if let Some(message) = notice {
            self.volumes.ejecting = None;
            self.app.notice(message);
        }
    }

    pub(super) fn eject_button(&self, node: &Node, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let Node::Local(root) = node else { return None };
        let drive = self
            .volumes
            .drives
            .iter()
            .find(|d| d.removable && d.root == *root)?
            .clone();
        let action = format!("Eject {}", drive.name());
        Some(
            kit::end_button(glyph(Icon::Eject, self.palette.ink))
                .id("eject")
                .cursor_pointer()
                .on_click(cx.listener(move |d, _, _, cx| {
                    cx.stop_propagation();
                    d.eject_drive(&drive, cx);
                    cx.notify();
                }))
                .button_label(action.clone())
                .hint(action, self.palette),
        )
    }

    fn eject_drive(&mut self, drive: &Drive, cx: &Context<Self>) {
        if self.volumes.ejecting.is_some() {
            return;
        }
        let node = Node::Local(drive.root.clone());
        if self.app.jobs.iter().any(|job| {
            job.pending() && (job.task.from.at_or_within(&node) || job.task.to.at_or_within(&node))
        }) {
            return self.app.notice(format!(
                "Finish or pause transfers on {} before ejecting.",
                drive.name()
            ));
        }
        self.app.notice(format!("Ejecting {}…", drive.name()));
        self.volumes.ejecting = Some(drive.root.clone());
        self.volumes.task = monitor(Some(drive.clone()), cx);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::{Path, visible};
    #[test]
    fn desktop_mounts_include_removable_media_and_exclude_system_mounts() {
        for s in ["/media/USB Drive", "/run/media/sam/Card", "/mnt/photos"] {
            assert!(visible(Path::new(s), false));
        }
        for s in ["/", "/boot/efi", "/var/lib", "/mnt-old", "/run/user/1000"] {
            assert!(!visible(Path::new(s), false));
        }
        assert!(visible(Path::new("/custom/USB"), true));
        assert!(!visible(Path::new("/"), true));
    }
}
