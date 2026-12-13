use super::*;
use crate::workspace::compare::{self, Plan, Scope, Visibility};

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
        let visible = Visibility {
            local: self.local.show_hidden,
            remote: self.remote.show_hidden,
        };
        let send = self.send.clone();
        let work = self.runtime.spawn(async move {
            let result = compare::scan(local, remote, sessions, visible)
                .await
                .map(|plan| {
                    let mut table = crate::ui::Table::default();
                    table.load(&plan);
                    Box::new((plan, table))
                });
            send.send(Event::Compared(token, result));
        });
        self.comparison = Comparison::Loading { token, work };
    }
    pub fn close_comparison(&mut self) {
        self.view.table = Default::default();
        if let Comparison::Loading { work, .. } = std::mem::take(&mut self.comparison) {
            work.abort();
        }
    }

    pub fn synchronize(&mut self, scope: Scope) {
        let Comparison::Ready(mut plan) = std::mem::take(&mut self.comparison) else {
            return;
        };
        self.view.table = Default::default();
        if self.node(Side::Local) != plan.local
            || self.node(Side::Remote) != plan.remote
            || self.connection.is_none()
        {
            self.notice("Folders changed. Please compare again.");
            return;
        }
        let tasks = plan.jobs(scope);
        plan.sent(scope);
        if !plan.rows.is_empty() {
            self.view.table.load(&plan);
            self.comparison = Comparison::Ready(plan);
        }
        if !tasks.is_empty() {
            self.add_tasks(tasks);
        }
    }

    pub fn tick(&mut self, rows: &[usize], source: Side, on: bool) {
        if let Comparison::Ready(plan) = &mut self.comparison {
            self.view.table.tick(plan, rows, source, on);
        }
    }
}
