//! One description drives the visible rows, search and keyboard actions.
use super::*;
use crate::model::Group;
use std::borrow::Cow;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    Appearance,
    Folders,
    History,
    Transfers,
    Editor,
    Connections,
    Updates,
}

impl Section {
    pub fn paper(self, p: Palette) -> Rgba {
        let color = match self {
            Self::Appearance => 0xff867b,
            Self::Folders => 0xffc575,
            Self::History => 0xb7a1ec,
            Self::Transfers => 0x7ad4be,
            Self::Editor => 0xe9b0c1,
            Self::Connections => 0x93bff7,
            Self::Updates => 0xff9175,
        };
        kit::mix(rgb(color), p.surface, 0.12)
    }

    pub fn heading(self) -> (&'static str, Icon) {
        match self {
            Self::Appearance => ("Appearance", Icon::Sliders),
            Self::Folders => ("Folders", Icon::Documents),
            Self::History => ("History", Icon::Clock),
            Self::Transfers => ("Transfers", Icon::Transfers),
            Self::Editor => ("Editing", Icon::Rename),
            Self::Connections => ("Connections", Icon::Host),
            Self::Updates => ("Updates", Icon::Refresh),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Control {
    Themes,
    Check(bool, fn(&mut Desktop)),
    Edit(Value),
    Button(&'static str, fn(&mut Desktop)),
    Status,
}

pub(super) struct Item {
    pub section: Section,
    pub name: &'static str,
    pub note: Cow<'static, str>,
    pub control: Control,
}

impl Item {
    pub(super) fn new(section: Section, name: &'static str, control: Control) -> Self {
        Self {
            section,
            name,
            note: "".into(),
            control,
        }
    }

    pub(super) fn note(mut self, note: impl Into<Cow<'static, str>>) -> Self {
        self.note = note.into();
        self
    }

    fn matches(&self, query: &str, include_notes: bool) -> bool {
        if query.is_empty() {
            return true;
        }
        let extra = match self.control {
            Control::Themes => "system light dark",
            Control::Button(verb, _) => verb,
            Control::Edit(Value::Bandwidth) => "speed rate kib/s",
            Control::Edit(Value::Files) => "parallel simultaneous",
            _ => "",
        };
        let text = format!(
            "{} {} {} {extra}",
            self.section.heading().0,
            self.name,
            if include_notes {
                self.note.as_ref()
            } else {
                ""
            }
        )
        .to_lowercase();
        query.split_whitespace().all(|word| text.contains(word))
    }
}

impl Desktop {
    fn flip(&mut self, field: fn(&mut crate::model::Preferences) -> &mut bool) {
        let prefs = &mut self.app.preferences;
        let option = field(prefs);
        *option = !*option;
        prefs.save();
    }

    pub(super) fn settings_items(&self, query: &str) -> Vec<Item> {
        use Control::*;
        use Section::*;
        let app = &self.app;
        let prefs = &app.preferences;
        let mut rows = vec![
            Item::new(Appearance, "Theme", Themes),
            Item::new(
                Appearance,
                "Reduce motion",
                Check(prefs.reduce_motion, |d| d.flip(|p| &mut p.reduce_motion)),
            ),
            Item::new(
                Folders,
                "Folders first",
                Check(prefs.folders_first, |d| d.flip(|p| &mut p.folders_first)),
            ),
            Item::new(
                Folders,
                "Show hidden files in new folders",
                Check(prefs.show_hidden, |d| d.flip(|p| &mut p.show_hidden)),
            ),
            Item::new(
                Folders,
                "Move deleted local files to the Trash",
                Check(prefs.trash, |d| d.flip(|p| &mut p.trash)),
            )
            .note("Remote files are deleted permanently"),
            Item::new(
                History,
                history::REMEMBER,
                Check(!app.book.private, Desktop::change_history),
            )
            .note("Turning this off clears recent places and transfer history"),
        ];
        if !app.book.private {
            rows.push(Item::new(
                History,
                "Reopen tabs on launch",
                Check(prefs.reopen_tabs, |d| {
                    d.app.reopen_tabs(!d.app.preferences.reopen_tabs)
                }),
            ));
        }
        if !app.book.recent.is_empty()
            || !app.jobs.group(Group::Finished).is_empty()
            || !app.jobs.group(Group::Failed).is_empty()
            || prefs.reopen_tabs
        {
            rows.push(
                Item::new(
                    History,
                    history::CLEAR,
                    Button("Clear", Desktop::request_clear),
                )
                .note("Forgets recent places, past transfers and the saved tab layout"),
            );
        }
        rows.extend([
            Item::new(Transfers, Value::Files.name(), Edit(Value::Files)),
            Item::new(Transfers, Value::Bandwidth.name(), Edit(Value::Bandwidth)),
            Item::new(
                Transfers,
                "Check each file after it arrives",
                Check(prefs.verify_copies, |d| d.flip(|p| &mut p.verify_copies)),
            )
            .note("Reads both copies again to verify their contents"),
            Item::new(
                Transfers,
                "Keep modification dates",
                Check(prefs.preserve_modified, |d| {
                    d.flip(|p| &mut p.preserve_modified)
                }),
            )
            .note("Applies to local and SFTP files"),
            Item::new(Editor, Value::Editor.name(), Edit(Value::Editor)),
            Item::new(
                Editor,
                "Upload remote files on save",
                Check(prefs.auto_upload_edits, |d| d.app.toggle_auto_upload()),
            )
            .note("When off, review changes before uploading"),
        ]);
        if !app.edits.is_empty() {
            rows.push(Item::new(
                Editor,
                "Files open in your editor",
                Button("Review", |d| d.ask(Dialog::Edits, "")),
            ));
        }
        rows.extend([
            Item::new(
                Connections,
                "Sites",
                Button("Manage", |d| d.ask(Dialog::Sites, "")),
            )
            .note("Save connections or import from FileZilla and Cyberduck"),
            Item::new(
                Connections,
                "Always use the system’s OpenSSH",
                Check(prefs.system_ssh, |d| d.flip(|p| &mut p.system_ssh)),
            )
            .note("Applies the next time you connect"),
            Item::new(
                Connections,
                "Show Tailscale devices",
                Check(self.view.tailnet, |d| {
                    d.apply(if d.view.tailnet {
                        Action::ForgetDevices
                    } else {
                        Action::LoadDevices
                    })
                }),
            )
            .note("Read this computer’s tailnet when choosing a host"),
            Item::new(
                Connections,
                "SSH configuration",
                Button("Reload", |d| d.apply(Action::ReloadHosts)),
            ),
        ]);
        self.update_items(&mut rows);
        let query = query.trim().to_lowercase();
        // An exact section or control match outranks incidental mentions
        // in help text, e.g. “transfers” in the clear-history warning.
        if !query.is_empty() {
            let include_notes = !rows.iter().any(|row| row.matches(&query, false));
            rows.retain(|row| row.matches(&query, include_notes));
        }
        rows
    }
}
