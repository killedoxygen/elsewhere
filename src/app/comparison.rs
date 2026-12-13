use super::*;
use crate::workspace::compare::{self, Plan};

#[derive(Default)]
pub enum Comparison {
    #[default]
    Closed,
    Loading {
        token: u64,
        work: tokio::task::JoinHandle<()>,
    },
    Ready(Plan),
    Error(String),
}
impl App {
    pub fn compare(&mut self) {
        self.close_comparison();
        let token = fastrand::u64(..);
        let local = self.node(Side::Local);
        let remote = self.node(Side::Remote);
        let sessions = self.pool.clone();
        let hidden = self.show_hidden;
        let send = self.send.clone();
        let work = self.runtime.spawn(async move {
            let result = compare::scan(local, remote, sessions, hidden).await;
            send.send(Event::Compared(token, result));
        });
        self.comparison = Comparison::Loading { token, work };
    }
    pub fn close_comparison(&mut self) {
        if let Comparison::Loading { work, .. } = std::mem::take(&mut self.comparison) {
            work.abort();
        }
    }
    pub fn synchronize(&mut self, upload: bool) {
        if let Comparison::Ready(plan) = std::mem::take(&mut self.comparison) {
            if self.node(Side::Local) != plan.local
                || self.node(Side::Remote) != plan.remote
                || self.connection.is_none()
            {
                self.notice("Folders changed. Please compare again.");
                return;
            }
            let tasks = plan.jobs(upload);
            if !tasks.is_empty() {
                self.add_tasks(tasks);
                self.view.transfers = true;
            }
        }
    }
}
