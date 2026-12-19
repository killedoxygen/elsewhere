//! Start what is waiting, as far as the hosts involved allow.
use super::*;
use anyhow::Context;
impl Model {
    pub(in crate::model) fn start_next(&mut self) {
        let mut active: std::collections::HashSet<_> = self
            .jobs
            .running()
            .map(|i| self.jobs[i].task.to.clone())
            .collect();
        let limit = engine::transfer::concurrency(&self.pool);
        let limit = match self.preferences.max_files {
            0 => limit,
            n => limit.min(n),
        };
        if active.len() >= limit {
            return;
        }
        let slots = self.slots.clone();
        let free = limit - active.len();
        let ready: Vec<_> = self
            .jobs
            .group(Group::Active)
            .iter()
            .filter(|&i| {
                let job = &self.jobs[i];
                matches!(job.status, Status::Waiting)
                    && job.task.hosts().all(|h| self.pool.contains_key(h))
                    && active.insert(job.task.to.clone())
            })
            .take(free)
            .collect();
        for index in ready {
            let mut job = self.jobs.edit(index).unwrap();
            job.status = Status::Running;
            job.started = Some(Instant::now());
            let task = job.task.clone();
            let current = task.route(&self.pool);
            let same = job.route.is_none() || job.route == current;
            if same {
                job.route = current;
            }
            let progress = job.progress.clone();
            if !self.book.private && job.edit.is_none() {
                progress.enable_checkpoints()
            }
            progress.configure(self.preferences.verify_copies, self.bandwidth.clone());
            progress.file_options(self.file_limit.clone(), self.preferences.preserve_modified);
            let moving = std::mem::take(&mut job.moving);
            let group = job.copy_group;
            if group.is_some() && !task.resume && task.policy == Policy::Ask {
                progress.track_output();
            }
            if moving {
                progress.prepare_move();
            }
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
                let result = if same {
                    task.run(engine.clone(), progress.clone()).await
                }else{
                    Err(anyhow::anyhow!("The transport or server identity changed. Reconnect to the original site or review the address and start a new transfer."))
                };
                if let Some(output) = progress.take_output()
                    && result.is_ok() && progress.skipped.load(Relaxed) == 0
                    && let Node::Local(path) = &task.to
                {
                    send.send(Event::Copied(undo::Changes::copy(path.clone(), output, group)));
                }
                if moving && result.is_ok() {
                    let cleanup = task.finish_move(&engine.pool, &progress).await
                        .context("Copied, but couldn’t finish the move. Check the original.");
                    send.send(Event::Edited(task.from.parent(), cleanup));
                }
                // A request can time out while the SSH process is still alive.
                // Only invalidate the known endpoint, never guess which host
                // failed in a cross-host copy.
                if engine.pool.len() == 1
                    && !progress.lost_channel()
                    && result.as_ref().is_err_and(transport_error)
                {
                    engine.pool.values().next().unwrap().abort();
                }
                // EOF can wake the reader just before the SSH process owner
                // observes the exit. Let that event reach the queue first.
                if result.as_ref().is_err_and(|e| !e.is::<Conflict>())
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
                send.send(Event::Finished {
                    index,
                    id: task.id,
                    result,
                    stale,
                });
            });
        }
    }
}

fn transport_error(error: &anyhow::Error) -> bool {
    use russh_sftp::{client::error::Error, protocol::StatusCode};
    error.chain().any(|cause| {
        if cause
            .downcast_ref::<reqwest::Error>()
            .is_some_and(|e| e.is_connect() || e.is_timeout())
            || cause
                .downcast_ref::<opendal::Error>()
                .is_some_and(|e| e.is_temporary())
            || matches!(
                cause.downcast_ref::<suppaftp::FtpError>(),
                Some(suppaftp::FtpError::ConnectionError(_))
            )
        {
            return true;
        }
        let sftp = cause.downcast_ref::<Error>().or_else(|| {
            cause
                .downcast_ref::<std::io::Error>()?
                .get_ref()?
                .downcast_ref::<Error>()
        });
        match sftp {
            Some(Error::Timeout) => true,
            Some(Error::Status(status)) => matches!(
                status.status_code,
                StatusCode::ConnectionLost | StatusCode::NoConnection
            ),
            _ => false,
        }
    })
}

#[test]
fn reconnect_only_on_transport_failures() {
    use russh_sftp::client::error::Error;
    use std::io;
    assert!(transport_error(&anyhow::Error::new(Error::Timeout)));
    assert!(transport_error(
        &anyhow::Error::new(io::Error::from(Error::Timeout)).context("read")
    ));
    for local in [io::ErrorKind::PermissionDenied, io::ErrorKind::TimedOut] {
        assert!(!transport_error(&io::Error::from(local).into()));
    }
    assert!(!transport_error(&anyhow::anyhow!("Timeout")));
}
