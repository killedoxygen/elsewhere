//! Only a summary lives in Settings. Checking or downloading never changes
//! the height of the preferences list or moves the user's current selection.
use super::*;
use crate::model::updates::{RELEASES, Update};
use crate::ui::menus::MenuList;

impl Desktop {
    pub(in crate::ui) fn settings_entry(&self, line: kit::Line) -> kit::Line {
        if self.app.updates.ready() {
            line.trail(detail("Update ready", self.palette.ink_2))
        } else {
            line
        }
    }

    pub(super) fn updates_link(&self, m: &mut MenuList) {
        let p = self.palette;
        let summary = match &self.app.updates.state {
            Update::Checking => "Checking…",
            Update::Downloading(_) => "Downloading…",
            Update::Available(_) => "Available",
            Update::Ready(..) => "Ready to install",
            Update::Failed(_) => "Try again",
            Update::Idle | Update::Current => env!("CARGO_PKG_VERSION"),
        };
        let link = kit::line(p)
            .name("Updates")
            .trail(detail(summary, p.ink_2))
            .trail(glyph(Icon::ChevronRight, p.ink_3).size(px(20.)));
        m.add(link, |d| d.ask(Dialog::Updates, ""));
    }

    pub(super) fn update_settings(&self, m: &mut MenuList) {
        let updates = &self.app.updates;
        let automatic = self.app.preferences.auto_update;
        let message = match &updates.state {
            Update::Idle if !updates.supported() => {
                "Use your package manager or install a new build from GitHub.".into()
            }
            Update::Idle if automatic => "Elsewhere checks for updates in the background.".into(),
            Update::Idle => "Automatic updates are off.".into(),
            Update::Checking => "Checking for updates…".into(),
            Update::Current => "Elsewhere is up to date.".into(),
            Update::Downloading(version) => format!("Downloading Elsewhere {version}…"),
            Update::Available(package) => format!("Elsewhere {} is available.", package.version),
            Update::Ready(version, _) if automatic => {
                format!("Quit to install Elsewhere {version}.")
            }
            Update::Ready(version, _) => format!("Elsewhere {version} is ready to install."),
            Update::Failed(message) => message.clone(),
        };
        m.push(
            div()
                .flex_none()
                .px(px(8.))
                .py(px(6.))
                .text_size(px(12.5))
                .line_height(px(18.))
                .text_color(self.palette.ink_2)
                .id("update-message")
                .role(Role::Status)
                .aria_label(message.clone())
                .child(message),
        );
        match &updates.state {
            Update::Checking | Update::Downloading(_) => {}
            Update::Ready(..) => {
                let item = m.item(Icon::Refresh, "Update and restart", "").strong(true);
                m.add(item, Self::update_and_restart);
            }
            Update::Available(_) if updates.supported() => {
                m.run(Icon::Downloads, "Download update", "", |d| {
                    d.app.download_update()
                });
            }
            _ => m.run(Icon::Refresh, "Check for updates", "", |d| {
                d.app.check_updates()
            }),
        }
        if updates.supported() {
            m.toggle("Install updates on close", "", automatic, |d| {
                d.app.toggle_updates()
            });
        }
        m.run(Icon::Open, "View releases on GitHub", "", |d| {
            d.app.open_local(RELEASES.into())
        });
    }
}
