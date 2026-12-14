//! Keyboard entry points for the menus that normally open from a specific control.
use super::*;
use crate::model::{Answer, Group};

impl Desktop {
    pub(in crate::ui) fn review_next(&mut self) {
        let next = [Group::Review, Group::Failed]
            .into_iter()
            .find_map(|group| self.app.jobs.group(group).iter().next());
        if let Some(i) = next {
            let id = self.app.jobs[i].task.id;
            self.open_menu(
                Menu::Review(id),
                point(px(self.layout.width / 2. - 112.), px(48.)),
            );
        } else {
            self.app.notice("No transfers need attention.");
        }
    }

    pub(super) fn review_menu(&self, m: &mut MenuList, id: u64) {
        let Some((_, job)) = self.app.jobs.find(id) else {
            m.say("This transfer has finished.");
            return;
        };
        m.title(job.task.to.name().to_owned(), job.task.to.parent().label());
        m.run(Icon::Eye, "Details…", "", move |d| d.details(id));
        if matches!(job.status, Status::Failed(_)) {
            let restart = job.restart_required;
            m.run(
                Icon::Refresh,
                if restart { "Start over" } else { "Try again" },
                "",
                move |d| {
                    if let Some((i, job)) = d.app.jobs.find(id)
                        && matches!(job.status, Status::Failed(_))
                        && restart == job.restart_required
                    {
                        d.apply(Action::Retry(i, restart));
                    }
                },
            );
        }
        for (answer, title, icon) in [
            (Answer::KeepBoth, "Keep both", Icon::Copy),
            (Answer::Skip, "Skip", Icon::Forward),
            (Answer::Merge, "Merge folders", Icon::Folder),
            (Answer::Replace, "Replace", Icon::Refresh),
        ] {
            if answer.applies(job, false) {
                m.action(icon, title, "", Action::Answer(vec![id], answer))
            }
        }
    }

    pub(super) fn workspace_menu(&self, m: &mut MenuList, side: Side) {
        let tab = self.app.folders.front(side);
        let at = point(px(self.layout.left_of(side) + 32.), px(48.));
        let mut open = |icon, name, menu| m.run(icon, name, "", move |d| d.open_menu(menu, at));
        open(Icon::Folder, "This folder", Menu::Folder(side));
        open(Icon::SortUp, "Sort by", Menu::Order(side));
        open(Icon::Swap, "Both folders", Menu::Pair);
        open(Icon::More, "This tab", Menu::Tab(tab.id));
        if self.app.folders.count(side) > 1 {
            open(Icon::Sidebar, "Other tabs", Menu::Tabs(side));
        }
        open(Icon::Clock, "History", Menu::Past(side));
        m.gap();
        if [Group::Review, Group::Failed]
            .iter()
            .any(|&g| !self.app.jobs.group(g).is_empty())
        {
            m.run(
                Icon::Warning,
                "Review transfer",
                "Ctrl ⇧ J",
                Self::review_next,
            );
        }
        if self.app.busy() {
            m.run(Icon::Transfers, "Transfer actions", "", move |d| {
                d.open_menu(Menu::Transfers, at)
            });
        }
        m.ask(
            Icon::Sliders,
            "Settings…",
            "Ctrl ,",
            Dialog::Settings,
            String::new(),
        );
    }
}
