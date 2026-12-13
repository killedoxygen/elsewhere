//! Apply the commands collected during one frame, after views release their borrows.
use super::{
    actions::Action,
    model::jobs,
    state::{Dialog, Focus},
};
use crate::{
    app::App,
    pane::{Column, Nav, Side},
};

impl App {
    pub(super) fn apply(&mut self, action: Action) {
        if self.connection.is_none() {
            match &action {
                Action::Select {
                    side: Side::Local, ..
                }
                | Action::Focus(Side::Local)
                | Action::Navigate(Side::Local, _)
                | Action::History(Side::Local, _)
                | Action::Deselect(Side::Local)
                | Action::Filter(Side::Local, _) => {
                    self.view.connect.local = true;
                }
                Action::Send(_) | Action::ChooseHost if !self.connecting() => {
                    self.view.connect.local = false;
                    self.choose_host();
                    return;
                }
                Action::Send(_) | Action::SendTo(..) | Action::Compare => return,
                _ => {}
            }
        }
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
            Action::SelectAll(side) => self.pane_mut(side).select_all(),
            Action::Deselect(side) => self.pane_mut(side).clear_selection(),
            Action::Sort(side, column) => {
                let pane = self.pane_mut(side);
                // A second click reverses. Sizes and dates start largest and newest first.
                pane.descending = if pane.column == column {
                    !pane.descending
                } else {
                    column != Column::Name
                };
                pane.column = column;
                pane.sort();
                pane.scroll_to = Some(0);
            }
            Action::Filter(side, text) => {
                let pane = self.pane_mut(side);
                pane.search = text;
                pane.filter();
                pane.scroll_to = Some(0);
            }
            Action::Edit(side, edit) => self.edit(side, edit),
            Action::ToggleHidden(side) => {
                self.pane_mut(side).toggle_hidden();
                if !matches!(self.comparison, crate::app::Comparison::Closed) {
                    self.compare();
                }
            }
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
            Action::Answer(ids, choice) => self.answer_conflicts(ids, choice),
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
            Action::Compare => self.compare(),
            Action::Review(source) => {
                if self.view.table.totals(source).count > 0 {
                    self.view.ask(
                        Dialog::Review {
                            source,
                            both: false,
                        },
                        String::new(),
                    );
                } else {
                    self.notice("Choose at least one item on this side.");
                }
            }
            Action::CloseCompare => self.close_comparison(),
            Action::Sync(scope) => self.synchronize(scope),
            Action::Tick { rows, source, on } => self.tick(&rows, source, on),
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
            Action::Batch(action) => self.batch(action),
            Action::Visit(index) => self.visit(index),
            Action::ClearFinished => {
                self.jobs.retain(|j| {
                    !matches!(
                        j.status,
                        crate::app::Status::Done | crate::app::Status::Canceled
                    )
                });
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
            Action::ForgetDevices => {
                self.view.connect.tailnet = false;
                self.view.preferences.tailnet = false;
                self.view.preferences.save();
                self.devices = crate::tailscale::Devices::Idle;
            }
            Action::LoadDevices => {
                self.view.connect.tailnet = true;
                if !self.view.preferences.tailnet {
                    self.view.preferences.tailnet = true;
                    self.view.preferences.save();
                }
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
                self.batch(crate::app::Batch::Close);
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
