//! Cut only the SSH process owned by a disposable fixture. Never run on a live host.
use crate::{
    launch::Launch,
    model::{Model, PaneId, Place, Status},
};
use anyhow::{Result, ensure};
use engine::transfer::{Node, Policy};
use explorer::Kind;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::Ordering::Relaxed,
    time::{Duration, Instant},
};

fn wait(app: &mut Model, condition: impl Fn(&Model) -> bool) -> Result<()> {
    let start = Instant::now();
    loop {
        app.update();
        if condition(app) {
            return Ok(());
        }
        if let Some(job) = app.jobs.last()
            && let Status::Failed(message) = &job.status
        {
            anyhow::bail!("transfer failed: {message}");
        }
        ensure!(
            start.elapsed() < Duration::from_secs(40),
            "timed out: {:?}",
            app.folders.front(PaneId::SECOND).ask.error
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
#[ignore = "run with tests/performance/wan.sh --disconnect"]
fn interrupted_copies() -> Result<()> {
    if std::env::var("ELSEWHERE_DROP_FIXTURE").as_deref() != Ok("1") {
        return Ok(());
    }
    let root = PathBuf::from(std::env::var_os("ELSEWHERE_WAN_LOCAL").unwrap());
    ensure!(
        root.is_absolute()
            && root
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .starts_with("elsewhere-wan.")
            && std::env::var_os("HOME").as_deref() == Some(root.join("home").as_os_str())
            && std::env::var_os("XDG_CONFIG_HOME").as_deref()
                == Some(root.join("config").as_os_str())
            && root.join("bin/ssh").is_file()
            && std::env::var("ELSEWHERE_WAN_HOST")? == "fixture"
    );
    let (wake, _) = async_channel::bounded(1);
    let mut app = Model::new(
        Launch {
            folder: Some(root.join("home")),
            remote: None,
            error: None,
        },
        wake,
    )?;
    let asking = app.folders.front(PaneId::SECOND).id;
    app.connect(asking, "fixture".into());
    wait(&mut app, |a| !a.pool.is_empty())?;
    let second = app.folders.open(PaneId::SECOND, Place::Asking);
    app.connect(second, "fixture".into());
    wait(&mut app, |a| {
        a.folders.on_host("fixture").count() == 2
            && a.folders.on_host("fixture").all(|tab| !tab.folder.loading)
    })?;
    ensure!(app.pool.len() == 1);
    let mut data = vec![0; 64 * 1024 * 1024 + 57];
    fastrand::Rng::with_seed(81).fill(&mut data);
    let src = root.join("payload");
    fs::write(&src, &data)?;
    let dest = root.join("downloads");
    fs::create_dir(&dest)?;
    let server = root.join("remote/payload");
    let upload_file = |app: &mut Model| {
        app.drop_into(
            vec![(Node::Local(src.clone()), Kind::File)],
            app.node(PaneId::SECOND).unwrap(),
            false,
        );
    };

    for (upload, helper_only) in [(true, false), (false, false), (true, true)] {
        if helper_only {
            fs::remove_file(&server)?;
        }
        let path = if upload {
            upload_file(&mut app);
            server.clone()
        } else {
            app.drop_into(
                vec![(
                    app.node(PaneId::SECOND).unwrap().child("payload")?,
                    Kind::File,
                )],
                Node::Local(dest.clone()),
                false,
            );
            dest.join("payload")
        };
        wait(&mut app, |a| {
            a.jobs.last().unwrap().progress.bytes.load(Relaxed) >= 5 * 1024 * 1024
        })?;
        ensure!(!path.exists(), "partial was already visible");
        if !upload {
            app.close_tab(second);
            ensure!(app.folders.front(PaneId::SECOND).id == asking && app.pool.len() == 1);
            let alive = std::sync::Arc::downgrade(&app.pool["fixture"]);
            // Keep the pane open while closing its last tab on this host.
            let picker = app.folders.open(PaneId::SECOND, Place::Asking);
            app.close_tab(asking);
            ensure!(app.folders.on_host("fixture").next().is_none());
            ensure!(
                app.pool.contains_key("fixture"),
                "closing a tab interrupted a running copy"
            );
            app.connect(picker, "fixture".into());
            ensure!(alive.ptr_eq(&std::sync::Arc::downgrade(&app.pool["fixture"])));
        }
        if upload {
            ensure!(
                app.jobs.last().unwrap().progress.striped.load(Relaxed),
                "parallel upload never started"
            );
        }
        let start = Instant::now();
        let session = std::sync::Arc::downgrade(app.pool.values().next().unwrap());
        if helper_only {
            app.pool
                .values()
                .next()
                .unwrap()
                .channels
                .as_ref()
                .unwrap()
                .interrupt_one()?;
        } else {
            app.pool.values().next().unwrap().abort();
        }
        wait(&mut app, |a| {
            !a.busy() && !a.pool.is_empty() && !a.pane(PaneId::SECOND).loading
        })?;
        let job = app.jobs.last().unwrap();
        ensure!(matches!(job.status, Status::Done) && job.interruptions == 1);
        ensure!(
            helper_only
                == session.ptr_eq(&std::sync::Arc::downgrade(
                    app.pool.values().next().unwrap()
                ))
        );
        if helper_only {
            ensure!(
                !job.progress.striped.load(Relaxed),
                "Expected fallback to the primary session"
            );
        }
        if upload && !helper_only {
            ensure!(app.folders.on_host("fixture").count() == 2);
            ensure!(app.folders.on_host("fixture").all(|t| t.node().is_some()));
        }
        let reused = job.progress.reused.load(Relaxed);
        ensure!(reused > 0 && reused < data.len() as u64);
        ensure!(fs::read(path)? == data, "recovered file differs");
        ensure!(
            job.task
                .partial()?
                .location()
                .label()
                .starts_with(root.to_str().unwrap())
        );
        ensure!(!PathBuf::from(job.task.partial()?.location().label()).exists());
        println!(
            "recovered {} in {:.3}s with {reused} bytes verified and reused",
            if helper_only {
                "single channel loss"
            } else if upload {
                "upload"
            } else {
                "download"
            },
            start.elapsed().as_secs_f64()
        );
    }

    // Drop an approved replacement, then change its source while offline.
    // The previous destination must survive until an explicit fresh start.
    fs::write(&server, b"keep this version")?;
    let index = app.jobs.len();
    upload_file(&mut app);
    wait(&mut app, |a| {
        matches!(a.jobs[index].status, Status::Conflict(_))
    })?;
    app.resolve(index, Policy::Replace, None);
    wait(&mut app, |a| {
        a.jobs[index].progress.bytes.load(Relaxed) >= 5 * 1024 * 1024
    })?;
    app.pool.values().next().unwrap().abort();
    data.extend_from_slice(b"new ending");
    fs::write(&src, &data)?;
    wait(&mut app, |a| a.jobs[index].restart_required)?;
    ensure!(matches!(app.jobs[index].status, Status::Failed(_)));
    ensure!(fs::read(&server)? == b"keep this version");
    let partial = PathBuf::from(app.jobs[index].task.partial()?.location().label());
    ensure!(partial.exists());
    app.retry(index, true);
    wait(&mut app, |a| !a.busy() && !a.pane(PaneId::SECOND).loading)?;
    ensure!(matches!(app.jobs[index].status, Status::Done));
    ensure!(fs::read(server)? == data && !partial.exists());
    println!("changed source preserved original until explicit restart");
    app.reopen_tabs(true);
    app.open_here(PaneId::FIRST, dest.clone());
    wait(&mut app, |a| !a.pane(PaneId::FIRST).loading)?;
    drop(app);
    let (wake, _) = async_channel::bounded(1);
    let mut app = Model::new(Launch::default(), wake)?;
    wait(&mut app, |a| {
        a.pool.contains_key("fixture")
            && !a.pane(PaneId::SECOND).loading
            && !a.pane(PaneId::FIRST).loading
    })?;
    ensure!(
        app.folders.active == PaneId::FIRST && app.node(PaneId::FIRST) == Some(Node::Local(dest))
    );
    ensure!(app.folders.count(PaneId::FIRST) == 2 && app.folders.on_host("fixture").count() == 1);
    let asking = app.folders.front(PaneId::SECOND).id;
    app.close_tab(asking);
    ensure!(app.pool.is_empty(), "last closed tab kept a session alive");
    Ok(())
}
