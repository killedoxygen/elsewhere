//! Apply the commands collected during one frame, after views release their borrows.
use super::{actions::Action, model::jobs, state::Dialog, widgets::field::Focus};
use crate::{
    app::App,
    pane::{Column, Nav, Side},
};

impl App {
    pub(super) fn apply(&mut self, action: Action) {
        match action {
            Action::Focus(side) => self.active = side,
            Action::Navigate(side, to) => self.navigate(side, Nav::Go, to),
            Action::History(side, nav) => self.history(side, nav),
            Action::Refresh(side) => self.refresh(side),
            Action::Open(side, row) => self.open_row(side, row),
            Action::Select {
                side,
                row,
                extend,
                toggle,
                reveal,
            } => {
                self.active = side;
                let pane = self.pane_mut(side);
                pane.select(row, extend, toggle);
                if reveal {
                    pane.scroll_to = Some(row);
                }
            }
            Action::SelectAll(side) => {
                let pane = self.pane_mut(side);
                pane.selected = (0..pane.visible.len()).collect();
            }
            Action::Deselect(side) => self.pane_mut(side).clear_selection(),
            Action::Sort(side, column) => {
                let hidden = self.show_hidden;
                let pane = self.pane_mut(side);
                // A second click reverses. Sizes and dates start largest and newest first.
                pane.descending = if pane.column == column {
                    !pane.descending
                } else {
                    column != Column::Name
                };
                pane.column = column;
                pane.sort(hidden);
                pane.scroll_to = Some(0);
            }
            Action::Filter(side, text) => {
                let hidden = self.show_hidden;
                let pane = self.pane_mut(side);
                pane.search = text;
                pane.filter(hidden);
                pane.scroll_to = Some(0);
            }
            Action::Scrolled(side, row) => {
                let pane = self.pane_mut(side);
                if pane.scroll_to == Some(row) {
                    pane.scroll_to = None;
                }
            }
            Action::Edit(side, edit) => self.edit(side, edit),
            Action::ToggleHidden => self.toggle_hidden(),
            Action::Send(side) => self.enqueue(side),
            Action::Drop(paths, to) => {
                if let Some(folder) = to {
                    self.send_to(
                        paths
                            .into_iter()
                            .map(|p| (crate::transfer::Node::Local(p), crate::files::Kind::File))
                            .collect(),
                        folder,
                    );
                } else {
                    self.drop_paths(paths);
                }
            }
            Action::Copy(side, desktop) => self.copy(side, desktop),
            Action::Paste(side) => self.paste(side),
            Action::SendTo(side, to) => self.copy_selection(side, to),
            Action::Pause(i) => self.pause(i),
            Action::Retry(i, restart) => self.retry(i, restart),
            Action::Resolve(i, policy, name) => self.resolve(i, policy, name),
            Action::OpenPair(p, link) => self.open_request(p.route(link), true),
            Action::Pin(name) => self.pin(name),
            Action::Forget(pair) => self.forget(pair),
            Action::Preview(side, row) => self.preview(side, row),
            Action::ClosePreview => self.close_preview(),
            Action::EditFile(node) => self.edit_file(node),
            Action::StopEdit(id) => self.stop_edit(id),
            Action::SetEditor(value) => {
                self.book.editor = (!value.trim().is_empty()).then(|| value.trim().to_owned());
                self.save_book();
            }
            Action::ToggleLink => self.toggle_link(),
            Action::Compare(side) => {
                self.view.sync_download = side == Side::Remote;
                self.view.ask(Dialog::Compare, String::new());
                self.compare();
            }
            Action::CloseCompare => self.close_comparison(),
            Action::Sync(up) => self.synchronize(up),
            Action::CheckChange(index, value) => {
                if let crate::app::Comparison::Ready(plan) = &mut self.comparison {
                    for (i, row) in plan.rows.iter_mut().enumerate() {
                        if index.is_none_or(|id| id == i) && row.available(!self.view.sync_download)
                        {
                            row.checked = value;
                        }
                    }
                }
            }
            Action::ClearHistory => self.clear_history(),
            Action::TogglePrivacy => {
                self.book.private = !self.book.private;
                if self.book.private {
                    self.clear_history();
                } else {
                    self.save_book();
                }
            }
            Action::Cancel(index) => {
                if index < self.jobs.len() {
                    self.cancel(index);
                }
            }
            Action::CancelAll => {
                for index in 0..self.jobs.len() {
                    if jobs::pending(&self.jobs[index]) {
                        self.cancel(index);
                    }
                }
            }
            Action::Visit(index) => self.visit(index),
            Action::ClearFinished => {
                self.jobs.retain(crate::app::Job::retained);
                self.save_jobs();
            }
            Action::Connect(target) => self.connect(target),
            Action::CancelConnect => {
                self.cancel_open();
                self.view.connect.focus = Focus::TakeAndSelect;
            }
            Action::Reconnect => self.reconnect(),
            Action::Disconnect => {
                self.disconnect();
            }
            Action::ChooseHost => self.choose_host(),
            Action::ReloadHosts => self.reload_hosts(),
            #[cfg(windows)]
            Action::Wsl(name) => self.list_wsl(name),
            Action::LoadDevices => {
                self.view.connect.tailnet = true;
                // Asking came from a click. Give the keyboard back to the field.
                self.view.connect.focus = Focus::Take;
                self.reload_devices();
            }
            Action::Reveal(path) => {
                if let Err(err) = open::that_detached(path) {
                    self.notice(err.to_string());
                }
            }
            Action::Notice(message) => self.notice(message),
            Action::Quit => {
                self.view.quitting = true;
                self.prepare_to_close();
            }
        }
    }

    fn visit(&mut self, index: usize) {
        let Some(job) = self.jobs.get(index) else {
            return;
        };
        let (side, folder) = jobs::destination(job);
        if side == Side::Remote && (self.connection.is_none() || self.target != job.target()) {
            self.open_request(
                crate::destination::Request {
                    host: job.target().to_string(),
                    path: Some(folder.label()),
                    ..Default::default()
                },
                true,
            );
            return;
        }
        self.active = side;
        self.navigate(side, Nav::Go, folder);
    }

    fn choose_host(&mut self) {
        if self.connecting() {
            return;
        }
        self.reload_hosts();
        if self.view.connect.tailnet {
            self.reload_devices();
        }
        self.view.connect.cursor = None;
        self.view.connect.focus = Focus::TakeAndSelect;
        if self.connection.is_some() {
            self.view.address.clear();
            self.view.connection_error = None;
            self.view.ask(Dialog::Connect, String::new());
        }
    }
}
