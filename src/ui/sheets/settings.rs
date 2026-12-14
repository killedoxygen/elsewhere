//! Settings: a short list of what is on or off, in the words of what it does.
use super::*;
use crate::ui::menus::MenuList;

impl Desktop {
    pub(super) fn settings(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let mut m = MenuList::new(cx, p);
        let app = &self.app;
        let prefs = &app.preferences;
        m.heading("Looks");
        let mut choices = row().h(px(30.)).flex_none().px(px(5.)).gap(px(3.));
        for (text, mode) in [
            ("System", None),
            ("Light", Some(false)),
            ("Dark", Some(true)),
        ] {
            let tab =
                button(text, p).when(prefs.dark == mode, |s| s.bg(p.pill).font_weight(STRONG));
            choices = choices.child(tab.tap(text, cx, move |d: &mut Self| {
                d.app.preferences.dark = mode;
                d.app.preferences.save()
            }))
        }
        m.push(choices);
        m.toggle("Reduce motion", "", prefs.reduce_motion, |d| {
            let v = &mut d.app.preferences;
            v.reduce_motion = !v.reduce_motion;
            v.save();
        });
        m.gap();
        m.heading("Folders");
        m.toggle("Folders first", "", prefs.folders_first, |d| {
            let v = &mut d.app.preferences;
            v.folders_first = !v.folders_first;
            v.save();
        });
        m.toggle(
            "Show hidden files in new folders",
            "",
            prefs.show_hidden,
            |d| {
                let v = &mut d.app.preferences;
                v.show_hidden = !v.show_hidden;
                v.save();
            },
        );
        m.toggle("Deleting here goes to the Trash", "", prefs.trash, |d| {
            let v = &mut d.app.preferences;
            v.trash = !v.trash;
            v.save();
        });
        m.toggle("Remember where I have been", "", !app.book.private, |d| {
            d.apply(Action::TogglePrivacy)
        });
        if !app.book.private {
            m.toggle("Reopen tabs on launch", "", prefs.reopen_tabs, |d| {
                d.app.reopen_tabs(!d.app.preferences.reopen_tabs)
            });
        }
        m.gap();
        m.heading("Sending");
        m.toggle(
            "Check each file after it arrives",
            "",
            prefs.verify_copies,
            |d| {
                let v = &mut d.app.preferences;
                v.verify_copies = !v.verify_copies;
                v.save();
            },
        );
        m.toggle(
            "Keep dates on local and SFTP files",
            "",
            prefs.preserve_modified,
            |d| {
                let v = &mut d.app.preferences;
                v.preserve_modified = !v.preserve_modified;
                v.save();
            },
        );
        let count = match prefs.max_files {
            0 => "Automatic".to_owned(),
            n => n.to_string(),
        };
        let item = m
            .item(Icon::Stepper, "Files at once", "")
            .trail(detail(count, p.ink_3).flex_none());
        let current = prefs.max_files.to_string();
        m.add(item, move |d| d.ask(Dialog::FileLimit, current.clone()));
        let speed = if prefs.bandwidth_kib == 0 {
            "As fast as it goes".to_owned()
        } else {
            format!("At most {} KiB a second", prefs.bandwidth_kib)
        };
        let limit = m.item(Icon::Stepper, speed, "");
        let now = prefs.bandwidth_kib.to_string();
        m.add(limit, move |d| d.ask(Dialog::Bandwidth, now.clone()));
        m.gap();
        m.heading("Elsewhere");
        let editor = app.book.editor.clone().unwrap_or_default();
        let shown = editor
            .split_whitespace()
            .next()
            .and_then(|path| path.rsplit(['/', '\\']).next())
            .map_or("System default".to_owned(), str::to_owned);
        let item = m
            .item(Icon::Rename, "Text editor", "")
            .trail(detail(shown, p.ink_3).flex_none());
        m.add(item, move |d| d.ask(Dialog::Editor, editor.clone()));
        if !app.edits.is_empty() {
            m.ask(
                Icon::Documents,
                "Files open in your editor…",
                "",
                Dialog::Edits,
                String::new(),
            )
        }
        m.ask(Icon::Bookmark, "Sites…", "", Dialog::Sites, String::new());
        m.toggle(
            "Always use the system’s OpenSSH",
            "",
            prefs.system_ssh,
            |d| {
                let v = &mut d.app.preferences;
                v.system_ssh = !v.system_ssh;
                v.save();
            },
        );
        m.toggle("Look for tailnet devices", "", self.view.tailnet, |d| {
            d.apply(if d.view.tailnet {
                Action::ForgetDevices
            } else {
                Action::LoadDevices
            })
        });
        m.action(
            Icon::Refresh,
            "Read SSH config again",
            "",
            Action::ReloadHosts,
        );
        if !app.book.recent.is_empty() || !app.jobs.is_empty() {
            m.action(
                Icon::Trash,
                "Forget recent places",
                "soft",
                Action::ClearHistory,
            )
        }
        m.gap();
        m.ask(Icon::Search, "Keys…", "?", Dialog::Keys, String::new());
        m.list
    }
}
