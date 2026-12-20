//! Keyboard entry points for the menus that normally open from a specific control.
use super::*;
use crate::model::Answer;

impl Desktop {
    pub(super) fn settings_command(&self, m: &mut MenuList) {
        let item = self.settings_entry(m.item(Icon::Sliders, "Settings"));
        m.add(m.shortcut(item, Cmd::Settings), Desktop::open_settings);
    }

    pub(in crate::ui) fn review_next(&mut self) {
        if let Some(menu) = self.pending_menu() {
            self.open_menu(
                menu,
                point(px(self.layout.width / 2. - 112.), px(metric::TOOLBAR)),
            );
        } else {
            self.app.notice("No transfers need attention.");
        }
    }

    pub(super) fn saved_edit_menu(&self, m: &mut MenuList, id: u64) {
        let Some(edit) = self
            .app
            .edits
            .get(&id)
            .filter(|e| e.pending_upload().is_some())
        else {
            m.say("No changes to upload.");
            return;
        };
        m.title(
            edit.copy.original.name().to_owned(),
            edit.copy.original.parent().label(),
        );
        m.run(Icon::Transfers, "Upload changes", move |d| {
            d.app.upload_edit(id)
        });
        m.run(Icon::Close, "Discard", move |d| d.app.discard_edit(id));
        m.gap();
        m.auto_upload(self.app.preferences.auto_upload_edits);
    }

    pub(super) fn review_menu(&self, m: &mut MenuList, id: u64) {
        let Some((_, job)) = self.app.jobs.find(id) else {
            m.say("This transfer has finished.");
            return;
        };
        m.title(job.task.to.name().to_owned(), job.task.to.parent().label());
        m.run(Icon::Eye, "Details…", move |d| d.details(id));
        if matches!(job.status, Status::Failed(_))
            && let Some(action) = JobAction::primary(job)
        {
            let title = if action == JobAction::Restart {
                "Start over"
            } else {
                "Try again"
            };
            m.run(Icon::Refresh, title, move |d| {
                if let Some((_, job)) = d.app.jobs.find(id)
                    && matches!(job.status, Status::Failed(_))
                    && JobAction::primary(job).as_ref() == Some(&action)
                {
                    d.apply(Action::Job(id, action.clone()));
                }
            });
        }
        for (answer, title, icon) in [
            (Answer::KeepBoth, "Keep both", Icon::Copy),
            (Answer::Skip, "Skip", Icon::Forward),
            (Answer::Merge, "Merge folders", Icon::Folder),
            (Answer::Replace, "Replace", Icon::Refresh),
        ] {
            if answer.applies(job, false) {
                m.action(icon, title, Action::Answer(vec![id], answer))
            }
        }
    }

    pub(super) fn workspace_menu(&self, m: &mut MenuList, side: PaneId) {
        let tab = self.app.folders.front(side);
        let at = self.layout.toolbar_anchor(side);
        let mut open = |icon, name, menu| m.run(icon, name, move |d| d.open_menu(menu, at));
        open(Icon::Folder, "This folder", Menu::Folder(side));
        if self.app.listing(side) && !self.comparing() {
            open(Icon::Eye, "View", Menu::View(side));
        }
        open(Icon::SortUp, "Sort by", Menu::Order(side));
        if self.app.folders.multiple() {
            open(Icon::Swap, "Both folders", Menu::Pair);
        }
        open(Icon::Sidebar, "Panes", Menu::Panes(side));
        open(Icon::More, "This tab", Menu::Tab(tab.id));
        if self.layout.compact || self.app.folders.count(side) > 1 {
            open(Icon::Sidebar, "Other tabs", Menu::Tabs(side));
        }
        if self.app.listing(side) {
            open(
                Icon::GoTo,
                "Path",
                Menu::Navigate {
                    side,
                    include_back: true,
                },
            );
        }
        open(Icon::Clock, "History", Menu::Past(side));
        m.gap();
        if self.pending_menu().is_some() {
            m.add(
                m.bound(Icon::Warning, "Review transfer", Cmd::Review),
                Self::review_next,
            );
        }
        if self.app.busy() {
            m.run(Icon::Transfers, "Transfer actions", move |d| {
                d.open_menu(Menu::Transfers, at)
            });
        }
        self.settings_command(m);
    }
}
