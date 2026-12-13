use super::*;
impl App {
    pub(in crate::app) fn start_next(&mut self) {
        let mut active: std::collections::HashSet<_> = self
            .jobs
            .iter()
            .filter(|j| matches!(j.status, Status::Running))
            .map(|j| j.task.to.clone())
            .collect();
        if active.len() >= PARALLEL_FILES {
            return;
        }
        let slots = self.slots.clone();
        for job in &mut self.jobs {
            if !matches!(job.status, Status::Waiting)
                || !job.task.hosts().all(|h| self.pool.contains_key(h))
                || !active.insert(job.task.to.clone())
            {
                continue;
            }
            job.status = Status::Running;
            job.started = Some(Instant::now());
            let task = job.task.clone();
            let progress = job.progress.clone();
            let pool = task
                .hosts()
                .map(|h| (h.to_owned(), self.pool[h].clone()))
                .collect();
            let engine = Engine {
                pool,
                slots: slots.clone(),
            };
            let send = self.send.clone();
            self.runtime.spawn(async move {
                let result = task.run(engine.clone(), progress.clone()).await;
                // EOF can wake the reader just before the SSH process owner
                // observes the exit. Let that event reach the queue first.
                if result.is_err()
                    && !progress.cancel.load(Relaxed)
                    && !progress.pause.load(Relaxed)
                    && !engine.pool.is_empty()
                {
                    tokio::time::sleep(Duration::from_millis(80)).await;
                }
                let stale = engine
                    .pool
                    .iter()
                    .filter(|(_, s)| s.closed())
                    .map(|(h, s)| (h.clone(), Arc::downgrade(s)))
                    .collect();
                send.send(Event::Finished(task.id, result, stale));
            });
            if active.len() >= PARALLEL_FILES {
                break;
            }
        }
    }
}
