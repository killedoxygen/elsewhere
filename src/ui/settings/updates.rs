//! The installed version and the action available for this installation.
use super::*;
use crate::model::updates::{Setup, Update};

pub(super) const NOTES: &str = "Release notes";

impl Desktop {
    pub(super) fn update_items(&self, rows: &mut Vec<Item>) {
        use Control::*;
        use items::Section::Updates;
        let updates = &self.app.updates;
        let automatic = self.app.preferences.auto_update;
        if let Some(state) = updates.setup() {
            let note = match state {
                Setup::Installed | Setup::Exists => {
                    "Quit this copy and open Elsewhere from Applications to receive updates."
                }
                Setup::Failed(reason) => reason,
                Setup::Invalid => "Get a fresh download from the official release.",
                _ => "Install Elsewhere in Applications to receive automatic updates.",
            };
            rows.push(
                Item::new(
                    Updates,
                    "Running a downloaded copy",
                    Button("Installation…", |d| d.ask(Dialog::Install, "")),
                )
                .note(note),
            );
        }
        if updates.supported() {
            rows.push(
                Item::new(
                    Updates,
                    "Install updates on close",
                    Check(automatic, |d| d.app.toggle_updates()),
                )
                .note("Check for new versions and download them in the background"),
            );
        }
        rows.push(Item::new(
            Updates,
            NOTES,
            Button("View changelog", Self::open_changelog),
        ));
        let check = Button("Check for updates", |d| d.app.check_updates());
        let (note, action) = match &updates.state {
            Update::Idle if !updates.supported() && !updates.needs_install() => (
                "Use your package manager or install a new build from GitHub".into(),
                check,
            ),
            Update::Idle => (String::new(), check),
            Update::Current => ("You’re up to date".into(), check),
            Update::Checking => ("Checking for updates…".into(), Status),
            Update::Downloading(version) => (format!("Downloading Elsewhere {version}…"), Status),
            Update::Available(package) => (
                format!("Elsewhere {} is available", package.version),
                if updates.supported() {
                    Button("Download update", |d| d.app.download_update())
                } else {
                    check
                },
            ),
            Update::Ready(version, _) => (
                if automatic {
                    format!("Quit to install Elsewhere {version}")
                } else {
                    format!("Elsewhere {version} is ready to install")
                },
                Button("Update and restart", Self::update_and_restart),
            ),
            Update::Failed(message) => (message.clone(), check),
        };
        rows.push(
            Item::new(
                Updates,
                concat!("Elsewhere ", env!("CARGO_PKG_VERSION")),
                action,
            )
            .note(note),
        );
    }
}
