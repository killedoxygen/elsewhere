//! Setting the two folders in front against each other.
mod table;

pub use table::{Line, Table};

use super::*;
use engine::compare::{self, Plan, Scope, Visibility};

#[derive(Default)]
pub enum Comparison {
    #[default]
    Closed,
    Loading {
        token: u64,
        work: tokio::task::JoinHandle<()>,
    },
    Ready(Box<Plan>, Box<Table>),
    Error(String),
}

impl Comparison {
    pub fn is_open(&self) -> bool {
        !matches!(self, Self::Closed)
    }

    pub fn table(&self) -> Option<&Table> {
        match self {
            Self::Ready(_, table) => Some(&**table),
            _ => None,
        }
    }

    pub fn table_mut(&mut self) -> Option<&mut Table> {
        match self {
            Self::Ready(_, table) => Some(&mut **table),
            _ => None,
        }
    }
}

impl Model {
    pub fn compare(&mut self) {
        if !self.folders.multiple() {
            return;
        }
        self.close_comparison();
        let (Some(left), Some(right)) = (
            self.node(self.folders.member(Side::Left)),
            self.node(self.folders.member(Side::Right)),
        ) else {
            return;
        };
        if !self.listing(self.folders.member(Side::Left))
            || !self.listing(self.folders.member(Side::Right))
        {
            return;
        }
        let token = fastrand::u64(..);
        let sessions = self.pool.clone();
        let visible = Visibility {
            left: self.pane(self.folders.member(Side::Left)).show_hidden,
            right: self.pane(self.folders.member(Side::Right)).show_hidden,
        };
        let send = self.send.clone();
        let work = self.runtime.spawn(async move {
            let result = compare::scan(left, right, sessions, visible)
                .await
                .map(|plan| {
                    let mut table = Table::default();
                    table.load(&plan);
                    Box::new((plan, table))
                });
            send.send(Event::Compared(token, result));
        });
        self.comparison = Comparison::Loading { token, work };
    }

    pub(super) fn compared(&mut self, token: u64, result: Result<Box<(Plan, Table)>>) {
        if matches!(self.comparison, Comparison::Loading { token: t, .. } if token == t) {
            self.comparison = match result {
                Ok(result) => {
                    let (plan, table) = *result;
                    Comparison::Ready(Box::new(plan), Box::new(table))
                }
                Err(e) => Comparison::Error(format!("{e:#}")),
            };
        }
    }

    pub fn close_comparison(&mut self) {
        if let Comparison::Loading { work, .. } = std::mem::take(&mut self.comparison) {
            work.abort();
        }
    }

    /// Send what is ticked, in one direction or both, and keep the rest on show.
    pub fn synchronize(&mut self, scope: Scope) {
        let Comparison::Ready(mut plan, mut table) = std::mem::take(&mut self.comparison) else {
            return;
        };
        if self.node(self.folders.member(Side::Left)).as_ref() != Some(&plan.left)
            || self.node(self.folders.member(Side::Right)).as_ref() != Some(&plan.right)
            || !self.listing(self.folders.member(Side::Left))
            || !self.listing(self.folders.member(Side::Right))
        {
            self.notice("The folders changed. Compare them again.");
            return;
        }
        let tasks = plan.jobs(scope);
        plan.sent(scope);
        if !plan.rows.is_empty() {
            table.load(&plan);
            self.comparison = Comparison::Ready(plan, table);
        }
        if !tasks.is_empty() {
            self.add_tasks(tasks);
        }
    }

    pub fn tick(&mut self, rows: &[usize], source: Side, on: bool) {
        if let Comparison::Ready(plan, table) = &mut self.comparison {
            table.tick(plan, rows, source, on);
        }
    }
}
