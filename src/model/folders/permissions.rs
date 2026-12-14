//! A review belongs to one open prompt and one live session.
use super::Selection;
use crate::model::{Event, Model};
use anyhow::Result;
use engine::{remote::Remote, transfer::permissions::Plan};
use std::sync::{Arc, OnceLock, Weak};

pub struct Review {
    pub plan: Arc<OnceLock<Result<Plan>>>,
    session: Option<Weak<Remote>>,
}

impl Model {
    pub fn review_permissions(&self, items: &Selection) -> Review {
        let pool = self.pool.clone();
        let session = items
            .root
            .host()
            .and_then(|h| pool.get(h))
            .map(Arc::downgrade);
        let plan = Arc::new(OnceLock::new());
        let output = Arc::downgrade(&plan);
        let wake = self.send.wake.clone();
        let roots = items
            .names
            .iter()
            .map(|name| items.root.descend(name))
            .collect::<Result<_>>();
        self.runtime.spawn(async move {
            let result =
                async { Plan::prepare(roots?, &pool, || output.strong_count() == 0).await }.await;
            if let Some(reply) = output.upgrade() {
                let _ = reply.set(result);
                let _ = wake.try_send(());
            }
        });
        Review { plan, session }
    }

    pub fn change_permissions(&mut self, items: &Selection, review: Review, mode: u32) {
        let pool = self.pool.clone();
        let root = items.root.clone();
        if let Some(host) = root.host()
            && !pool.get(host).is_some_and(|s| {
                review
                    .session
                    .as_ref()
                    .is_some_and(|original| original.ptr_eq(&Arc::downgrade(s)))
            })
        {
            return self.notice("The connection changed. Review the folder again.");
        }
        let send = self.send.clone();
        self.runtime.spawn(async move {
            if let Some(Ok(plan)) = review.plan.get() {
                let result = plan.apply(&pool, mode).await;
                send.send(Event::Edited(root, result));
            }
        });
    }
}
