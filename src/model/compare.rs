//! Setting the two folders in front against each other.
mod table;

pub use table::{Line, Table};

use super::*;
use engine::compare::{Plan, Scope, Visibility, scan};

pub(super) type Compared = Result<Box<(Plan, Table)>>;

#[derive(Default)]
pub enum Comparison {
    #[default]
    Closed,
    Loading {
        token: u64,
        work: tokio::task::JoinHandle<()>,
    },
    Ready(Box<(Plan, Table)>),
    Error(String),
}

impl Comparison {
    pub fn is_open(&self) -> bool {
        !matches!(self, Self::Closed)
    }

    pub fn ready(&self) -> Option<&(Plan, Table)> {
        match self {
            Self::Ready(result) => Some(result),
            _ => None,
        }
    }

    pub fn ready_mut(&mut self) -> Option<&mut (Plan, Table)> {
        match self {
            Self::Ready(result) => Some(result),
            _ => None,
        }
    }
}

impl Model {
    fn comparison_tabs(&self) -> Option<[&Tab; 2]> {
        let tabs = self.folders.pair().map(|id| self.folders.front(id));
        tabs.iter()
            .all(|tab| self.stage(tab.id) == Stage::Open)
            .then_some(tabs)
    }

    pub fn compare(&mut self) {
        if !self.folders.multiple() {
            return;
        }
        self.close_comparison();
        let Some([left, right]) = self.comparison_tabs() else {
            return;
        };
        let visible = Visibility {
            left: left.folder.show_hidden,
            right: right.folder.show_hidden,
        };
        let (Some(left), Some(right)) = (left.node(), right.node()) else {
            return;
        };
        let token = fastrand::u64(..);
        let sessions = self.pool.clone();
        let work = self.dispatch(async move {
            let result = scan(left, right, sessions, visible).await.map(|plan| {
                let mut table = Table::default();
                table.load(&plan);
                Box::new((plan, table))
            });
            Event::Compared(token, result)
        });
        self.comparison = Comparison::Loading { token, work };
    }

    pub(super) fn compared(&mut self, token: u64, result: Compared) {
        if matches!(self.comparison, Comparison::Loading { token: t, .. } if token == t) {
            self.comparison = match result {
                Ok(result) => Comparison::Ready(result),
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
        let Comparison::Ready(mut result) = std::mem::take(&mut self.comparison) else {
            return;
        };
        let (plan, table) = result.as_mut();
        if !self
            .comparison_tabs()
            .is_some_and(|[left, right]| left.shows(&plan.left) && right.shows(&plan.right))
        {
            self.notice("The folders changed. Compare them again.");
            return;
        }
        let tasks = plan.jobs(scope);
        plan.sent(scope);
        if !plan.rows.is_empty() {
            table.load(plan);
            self.comparison = Comparison::Ready(result);
        }
        self.add_tasks(tasks);
    }

    pub fn tick(&mut self, rows: &[usize], source: Side, on: bool) {
        if let Some((plan, table)) = self.comparison.ready_mut() {
            table.tick(plan, rows, source, on);
        }
    }
}
