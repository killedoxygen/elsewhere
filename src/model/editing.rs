//! Manual and automatic saves use one guarded upload path. Each edit has at
//! most one active upload and remembers the latest save that followed it.
use super::*;
use engine::{
    editor::{self, WorkingCopy},
    transfer::{Fingerprint, Guard},
};
use tokio::task::JoinHandle;

pub struct EditSession {
    pub copy: WorkingCopy,
    pending: Option<Fingerprint>,
    pub uploading: Option<u64>,
    watcher: JoinHandle<()>,
}

impl EditSession {
    /// A later save must wait for the upload in progress to finish.
    pub fn pending_upload(&self) -> Option<Fingerprint> {
        self.pending.filter(|_| self.uploading.is_none())
    }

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
            if let Err(e) = editor::launch(&self.runtime, file, self.book.editor.as_deref()) {
                self.notice(e.to_string())
            }
            return;
        }
        let pool = self.pool.clone();
        self.notice(format!("Opening {}…", node.name()));
        self.dispatch(async move { Event::OpenedEditor(WorkingCopy::prepare(node, &pool).await) });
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
        if let Err(e) = editor::launch(&self.runtime, &copy.file, self.book.editor.as_deref()) {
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
        let behavior = if self.preferences.auto_upload_edits {
            "Saves upload automatically."
        } else {
            "Review your changes after saving."
        };
        self.notice(format!("Editing {}. {behavior}", copy.original.name()));
        self.edits.insert(
            id,
            EditSession {
                copy,
                pending: None,
                uploading: None,
                watcher,
            },
        );
    }

    // Changing the preference is not approval for previously held edits.
    pub fn toggle_auto_upload(&mut self) {
        self.preferences.auto_upload_edits = !self.preferences.auto_upload_edits;
        self.preferences.save();
    }

    fn upload_if_enabled(&mut self, id: u64) {
        if self.preferences.auto_upload_edits && !self.quitting {
            self.upload_edit(id);
        }
    }

    pub(super) fn saved(&mut self, id: u64, hash: Fingerprint) {
        if self.quitting {
            return;
        }
        let Some(session) = self.edits.get_mut(&id) else {
            return;
        };
        // Remember a save even if it reverts the previous upload while that
        // upload is still crossing. Only its eventual reply says what is live.
        session.pending =
            (session.uploading.is_some() || hash != session.copy.saved).then_some(hash);
        if let Some(task) = session.uploading {
            let Some((index, job)) = self.jobs.find(task) else {
                return;
            };
            if matches!(job.status, Status::Running) {
                return;
            }
            // Never reuse an earlier decision for changed bytes. A paused or
            // failed upload stays under the user's control on the next save.
            let waiting = matches!(job.status, Status::Waiting);
            session.pending = (hash != session.copy.saved).then_some(hash);
            session.uploading = None;
            self.cancel(index);
            if !waiting {
                return;
            }
        }
        self.upload_if_enabled(id);
    }

    pub fn upload_edit(&mut self, id: u64) {
        let Some(session) = self.edits.get_mut(&id) else {
            return;
        };
        let Some(hash) = session.pending_upload() else {
            return;
        };
        if !self
            .pool
            .contains_key(session.copy.original.host().unwrap_or_default())
        {
            self.notice("Reconnect to this host before uploading your changes.");
            return;
        }
        let mut task = Transfer::new(
            Node::Local(session.copy.file.clone()),
            session.copy.original.clone(),
            Kind::File,
        );
        if task.route(&self.pool) != Some(session.copy.route) {
            self.notice(
                "This connection has changed. Reconnect to the original site before uploading.",
            );
            return;
        }
        task.guard = Some(Guard {
            source: Some(hash),
            destination: Some(session.copy.saved),
            ..Default::default()
        });
        task.policy = Policy::Replace;
        session.uploading = Some(task.id);
        let mut job = Job::new(task);
        job.route = Some(session.copy.route);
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
        if session.uploading != Some(job.task.id) {
            return;
        }
        if matches!(job.status, Status::Canceled) {
            session.uploading = None;
            self.notice(
                "Upload canceled. Your local copy is available under Files open in your editor.",
            );
            return;
        }
        if !matches!(job.status, Status::Done | Status::Running)
            && job.task.guard.as_ref().and_then(|g| g.source) != session.pending
        {
            session.uploading = None;
            session.pending = session.pending.filter(|next| *next != session.copy.saved);
            let retry_new_save = !matches!(job.status, Status::Paused | Status::Conflict(_));
            self.cancel(index);
            if retry_new_save {
                self.upload_if_enabled(id);
            }
            return;
        }
        if matches!(job.status, Status::Done)
            && let Some(hash) = job.task.guard.as_ref().and_then(|g| g.source)
        {
            session.copy.saved = hash;
            session.pending = session.pending.filter(|next| *next != hash);
            session.copy.original = job.task.to.clone();
            session.uploading = None;
            // A save during upload is compared against what actually landed.
            self.upload_if_enabled(id);
        }
    }

    // Stop watching first. A save made after the last watcher tick cannot
    // be silently deleted. Keep a recoverable working copy on this computer.
    pub fn discard_edit(&mut self, id: u64) {
        if self
            .edits
            .get(&id)
            .and_then(EditSession::pending_upload)
            .is_some()
            && let Some(edit) = self.edits.remove(&id)
        {
            self.jobs
                .retain(|job| job.edit != Some(id) || matches!(job.status, Status::Done));
            if let Some(file) = edit.close() {
                self.notice(format!(
                    "Upload discarded. Local copy kept at {}",
                    file.display()
                ));
            }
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
                    self.open_local(folder.to_path_buf());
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
