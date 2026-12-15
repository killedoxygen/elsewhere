//! The installed version and the action available for this installation.
use super::*;
use crate::model::updates::{RELEASES, Setup, Update};

pub(super) const NOTES: &str = "Release notes";

/// The corner, shelf and Settings share the same action throughout a download.
#[derive(Clone, Copy)]
pub(in crate::ui) struct UpdateAction {
    pub label: &'static str,
    pub icon: Icon,
    run: Option<fn(&mut Desktop)>,
}

impl UpdateAction {
    fn control(self) -> Control {
        self.run
            .map_or(Control::Status, |run| Control::Button(self.label, run))
    }

    pub fn bind(self, face: Div, cx: &Context<Desktop>) -> Stateful<Div> {
        match self.run {
            Some(run) => face.tap(self.label, cx, run).role(Role::Button),
            None => face.id(self.label).role(Role::Status),
        }
        .aria_label(self.label)
    }

    pub fn shelf_entry(self, p: Palette, cx: &Context<Desktop>) -> Stateful<Div> {
        let line = kit::line(p)
            .aside()
            .glyph(self.icon, p.accent)
            .name(self.label);
        let line = if self.run.is_none() {
            line.still()
        } else {
            line
        };
        self.bind(line.into_row(), cx)
    }
}

impl Desktop {
    pub(in crate::ui) fn update_action(&self) -> Option<UpdateAction> {
        let updates = &self.app.updates;
        Some(match &updates.state {
            Update::Available(_) if updates.supported() => UpdateAction {
                label: "Download update",
                icon: Icon::Downloads,
                run: Some(|d| d.app.download_update()),
            },
            Update::Available(_) => UpdateAction {
                label: "View update",
                icon: Icon::Open,
                run: Some(|d| {
                    if let Update::Available(package) = &d.app.updates.state {
                        let url = format!("{RELEASES}/tag/v{}", package.version);
                        d.app.open_local(url.into());
                    }
                }),
            },
            Update::Downloading(_) => UpdateAction {
                label: "Downloading…",
                icon: Icon::Clock,
                run: None,
            },
            Update::Ready(..) => UpdateAction {
                label: "Update and restart",
                icon: Icon::Refresh,
                run: Some(Self::update_and_restart),
            },
            _ => return None,
        })
    }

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
        // Manual installations can always check again here. The shelf links
        // directly to the release while it is available.
        let check = Button("Check for updates", |d| d.app.check_updates());
        let action = match &updates.state {
            Update::Checking => Status,
            Update::Available(_) if !updates.supported() => check,
            _ => self.update_action().map_or(check, UpdateAction::control),
        };
        let note = match &updates.state {
            Update::Idle if !updates.supported() && !updates.needs_install() => {
                "Use your package manager or install a new build from GitHub".into()
            }
            Update::Idle => String::new(),
            Update::Current => "You’re up to date".into(),
            Update::Checking => "Checking for updates…".into(),
            Update::Downloading(version) => format!("Downloading Elsewhere {version}…"),
            Update::Available(package) => format!("Elsewhere {} is available", package.version),
            Update::Ready(version, _) if automatic => {
                format!("Quit to install Elsewhere {version}")
            }
            Update::Ready(version, _) => format!("Elsewhere {version} is ready to install"),
            Update::Failed(message) => message.clone(),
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
