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
    pub fn heading(self) -> (&'static str, Icon, u32) {
        match self {
            Self::Appearance => ("Appearance", Icon::Sliders, 0xff867b),
            Self::Folders => ("Folders", Icon::Documents, 0xffc575),
            Self::History => ("History", Icon::Clock, 0xb7a1ec),
            Self::Transfers => ("Transfers", Icon::Transfers, 0x7ad4be),
            Self::Editor => ("Editing", Icon::Rename, 0xe9b0c1),
            Self::Connections => ("Connections", Icon::Host, 0x93bff7),
            Self::Updates => ("Updates", Icon::Refresh, 0xff9175),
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
    pub(super) fn settings_items(&self, query: &str) -> Vec<Item> {
        use Control::*;
        use Section::*;
        let app = &self.app;
        let prefs = &app.preferences;
        // The check mark and its click handler must refer to the same preference.
        macro_rules! preference {
            ($section:ident, $name:literal, $field:ident) => {
                Item::new(
                    $section,
                    $name,
                    Check(prefs.$field, |d| d.app.preferences.flip(|p| &mut p.$field)),
                )
            };
        }
        let edit =
            |section, value: Value| Item::new(section, value.description().name, Edit(value));
        let mut rows = vec![
            Item::new(Appearance, "Theme", Themes),
            preference!(Appearance, "Reduce motion", reduce_motion),
            preference!(Folders, "Folders first", folders_first),
            preference!(Folders, "Show hidden files in new folders", show_hidden),
            preference!(Folders, "Move deleted local files to the Trash", trash)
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
            edit(Transfers, Value::Files),
            edit(Transfers, Value::Bandwidth),
            preference!(Transfers, "Check each file after it arrives", verify_copies)
                .note("Reads both copies again to verify their contents"),
            preference!(Transfers, "Keep modification dates", preserve_modified)
                .note("Applies to local and SFTP files"),
            edit(Editor, Value::Editor),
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
            preference!(Connections, "Always use the system’s OpenSSH", system_ssh)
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
