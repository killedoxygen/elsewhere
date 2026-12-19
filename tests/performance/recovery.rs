//! Exercise real worker events that arrive after history removal shifts job indices.
use super::*;
use crate::model::PaneId;
use crate::model::{Answer, Batch};
use std::path::Path;

pub(super) fn exercise(
    app: &mut Model,
    updates: &async_channel::Receiver<()>,
    root: &Path,
) -> Result<()> {
    let source = root.join("resume");
    fs::create_dir(&source)?;
    let mut paths = Vec::new();
    for i in 0..64 {
        let path = source.join(format!("resume-{i}"));
        fs::write(&path, format!("payload {i}"))?;
        paths.push(path);
    }
    let settle = |app: &mut Model| -> Result<()> {
        while app.busy() || app.pane(PaneId::SECOND).loading {
            updates.recv_blocking()?;
            app.update();
        }
        Ok(())
    };
    let upload = |app: &mut Model| {
        let files = paths
            .iter()
            .map(|p| (Node::Local(p.clone()), Kind::File))
            .collect();
        app.drop_into(files, app.node(PaneId::SECOND).unwrap(), false);
    };
    upload(app);
    app.batch(Batch::Pause);
    app.clear_history();
    settle(app)?;
    assert_eq!(app.jobs.len(), paths.len());
    assert!(app.jobs.iter().any(|j| matches!(j.status, Status::Paused)));
    app.batch(Batch::Resume);
    settle(app)?;
    assert!(app.jobs.iter().all(|j| matches!(j.status, Status::Done)));
    for path in &paths {
        assert_eq!(
            fs::read(path)?,
            fs::read(root.join("remote").join(path.file_name().unwrap()))?
        );
        fs::write(path, "must not overwrite")?;
    }
    upload(app);
    settle(app)?;
    let conflicts: Vec<_> = app
        .jobs
        .iter()
        .filter(|j| matches!(j.status, Status::Conflict(_)))
        .map(|j| j.task.id)
        .collect();
    assert_eq!(conflicts.len(), 64);
    app.answer_conflicts(conflicts, Answer::Skip);
    for i in 0..64 {
        assert_eq!(
            fs::read_to_string(root.join(format!("remote/resume-{i}")))?,
            format!("payload {i}")
        );
    }
    assert_eq!(
        app.jobs
            .iter()
            .filter(|j| matches!(j.status, Status::Canceled))
            .count(),
        64
    );
    Ok(())
}
