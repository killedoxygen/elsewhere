//! Files opened in the user's own editor. A save is a guarded transfer back to where the
//! file came from.
use super::*;
use engine::{
    editor::{self, WorkingCopy},
    transfer::{Fingerprint, Guard},
};
use tokio::task::JoinHandle;

pub struct EditSession {
    pub copy: WorkingCopy,
    pub pending: Option<Fingerprint>,
    pub uploading: Option<u64>,
    pub unsynced: bool,
    watcher: JoinHandle<()>,
}

impl EditSession {
    fn close(self) -> Option<PathBuf> {
        self.watcher.abort();
        let file = self.copy.file.clone();
        let different = std::fs::read(&file)
            .map(|data| {
                use sha2::Digest;
                let hash: Fingerprint = sha2::Sha256::digest(data).into();
                hash != self.copy.saved
            })
            .unwrap_or(true);
        if different {
            let _ = self.copy.directory.keep();
            Some(file)
        } else {
            None
        }
    }
}
impl Model {
    pub fn edit_file(&mut self, node: Node) {
        let already = match &node {
            Node::Local(file) => Some(file),
            _ => self
                .edits
                .values()
                .find(|e| e.copy.original == node)
                .map(|e| &e.copy.file),
        };
        if let Some(file) = already {
            if let Err(e) = editor::launch(file, self.book.editor.as_deref()) {
                self.notice(e.to_string())
            }
            return;
        }
        let pool = self.pool.clone();
        let send = self.send.clone();
        self.notice(format!("Opening {}…", node.name()));
        self.runtime.spawn(async move {
            send.send(Event::OpenedEditor(WorkingCopy::prepare(node, &pool).await));
        });
    }

    pub(super) fn opened_editor(&mut self, result: Result<WorkingCopy>) {
        let copy = match result {
            Ok(c) => c,
            Err(e) => {
                self.notice(e.to_string());
                return;
            }
        };
        if self
            .edits
            .values()
            .any(|e| e.copy.original == copy.original)
        {
            return;
        }
        if let Err(e) = editor::launch(&copy.file, self.book.editor.as_deref()) {
            self.notice(e.to_string());
            return;
        }
        let id = fastrand::u64(..);
        let send = self.send.clone();
        let watcher =
            self.runtime
                .spawn(editor::watch(copy.file.clone(), copy.saved, move |hash| {
                    send.send(Event::Saved(id, hash))
                }));
        self.notice(format!(
            "Editing {}. Saves will upload to {}.",
            copy.original.name(),
            copy.original.host().unwrap_or_default()
        ));
        self.edits.insert(
            id,
            EditSession {
                copy,
                pending: None,
                uploading: None,
                unsynced: false,
                watcher,
            },
        );
    }
    pub(super) fn saved(&mut self, id: u64, hash: Fingerprint) {
        if self.quitting {
            return;
        }
        let Some(session) = self.edits.get_mut(&id) else {
            return;
        };
        session.unsynced = hash != session.copy.saved;
        if let Some(id) = session.uploading
            && let Some((i, job)) = self.jobs.find(id)
            && matches!(job.status, Status::Failed(_))
        {
            self.jobs.edit(i).unwrap().status = Status::Canceled;
            session.uploading = None;
        }
        if session.uploading.is_some()
            || !self
                .pool
                .contains_key(session.copy.original.host().unwrap_or_default())
        {
            session.pending = Some(hash);
            return;
        }
        if hash == session.copy.saved {
            return;
        }
        let mut task = Transfer::new(
            Node::Local(session.copy.file.clone()),
            session.copy.original.clone(),
            Kind::File,
        );
        task.guard = Some(Guard {
            source: Some(hash),
            destination: Some(session.copy.saved),
            ..Default::default()
        });
        task.policy = Policy::Replace;
        session.uploading = Some(task.id);
        let mut job = Job::new(task);
        job.edit = Some(id);
        self.jobs.push(job);
        self.start_next();
    }
    pub(super) fn uploaded_edit(&mut self, index: usize) {
        let job = &self.jobs[index];
        let Some(id) = job.edit else { return };
        let Some(session) = self.edits.get_mut(&id) else {
            return;
        };
        if matches!(job.status, Status::Canceled) {
            session.uploading = None;
            session.pending = None;
            self.notice("Save skipped. Your local copy is still available under Open edits.");
            return;
        }
        if matches!(job.status, Status::Failed(_))
            && let Some(next) = session.pending.take()
        {
            session.uploading = None;
            self.jobs.remove(index);
            self.saved(id, next);
            return;
        }
        if matches!(job.status, Status::Done)
            && let Some(hash) = job.task.guard.as_ref().and_then(|g| g.source)
        {
            session.copy.saved = hash;
            session.unsynced = false;
            session.copy.original = job.task.to.clone();
            session.uploading = None;
            if let Some(next) = session.pending.take() {
                self.saved(id, next);
            }
        }
    }
    pub(super) fn flush_edits(&mut self) {
        let ready: Vec<_> = self
            .edits
            .iter_mut()
            .filter(|(_, e)| {
                e.uploading.is_none()
                    && self
                        .pool
                        .contains_key(e.copy.original.host().unwrap_or_default())
            })
            .filter_map(|(&id, e)| Some((id, e.pending.take()?)))
            .collect();
        for (id, hash) in ready {
            self.saved(id, hash);
        }
    }
    pub fn stop_edit(&mut self, id: u64) {
        if self.jobs.iter().any(|j| j.edit == Some(id) && j.pending()) {
            self.notice("Finish the upload before closing this edit.");
            return;
        }
        if let Some(session) = self.edits.remove(&id) {
            self.jobs
                .retain(|job| job.edit != Some(id) || matches!(job.status, Status::Done));
            if let Some(file) = session.close() {
                self.notice(format!("Unsynced changes kept at {}", file.display()));
                if let Some(folder) = file.parent() {
                    let _ = open::that_detached(folder);
                }
            } else {
                self.notice("Stopped watching for saves.");
            }
        }
    }
}
impl Drop for Model {
    fn drop(&mut self) {
        self.save_tabs();
        for session in std::mem::take(&mut self.edits).into_values() {
            session.close();
        }
    }
}
