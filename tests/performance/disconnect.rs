//! Cut only the SSH process owned by a disposable fixture. Never run on a live host.
use crate::{
    app::{App, Status},
    destination::Launch,
    pane::Side,
    transfer::{Node, Policy},
};
use anyhow::{Result, ensure};
use explorer::Kind;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::Ordering::Relaxed,
    time::{Duration, Instant},
};

fn wait(app: &mut App, condition: impl Fn(&App) -> bool) -> Result<()> {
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
            app.view.connection_error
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
    let mut app = App::new(
        Launch {
            folder: Some(root.join("home")),
            remote: None,
            error: None,
        },
        wake,
    )?;
    app.connect("fixture".into());
    wait(&mut app, |a| a.connection.is_some())?;
    let mut data = vec![0; 64 * 1024 * 1024 + 57];
    fastrand::Rng::with_seed(81).fill(&mut data);
    let src = root.join("payload");
    fs::write(&src, &data)?;
    let dest = root.join("downloads");
    fs::create_dir(&dest)?;
    let server = root.join("remote/payload");

    for (upload, helper_only) in [(true, false), (false, false), (true, true)] {
        if helper_only {
            fs::remove_file(&server)?;
        }
        let path = if upload {
            app.drop_paths(vec![src.clone()]);
            server.clone()
        } else {
            app.send_to(
                vec![(app.node(Side::Remote).child("payload")?, Kind::File)],
                Node::Local(dest.clone()),
            );
            dest.join("payload")
        };
        wait(&mut app, |a| {
            a.jobs.last().unwrap().progress.bytes.load(Relaxed) >= 5 * 1024 * 1024
        })?;
        ensure!(!path.exists(), "partial was already visible");
        if upload {
            ensure!(
                app.jobs.last().unwrap().progress.striped.load(Relaxed),
                "parallel upload never started"
            );
        }
        let start = Instant::now();
        let session = std::sync::Arc::downgrade(app.connection.as_ref().unwrap());
        if helper_only {
            app.connection
                .as_ref()
                .unwrap()
                .channels
                .as_ref()
                .unwrap()
                .interrupt_one()?;
        } else {
            app.connection.as_ref().unwrap().abort();
        }
        wait(&mut app, |a| {
            !a.busy() && a.connection.is_some() && !a.remote.loading
        })?;
        let job = app.jobs.last().unwrap();
        ensure!(matches!(job.status, Status::Done) && job.interruptions == 1);
        ensure!(
            helper_only
                == session.ptr_eq(&std::sync::Arc::downgrade(app.connection.as_ref().unwrap()))
        );
        if helper_only {
            ensure!(
                !job.progress.striped.load(Relaxed),
                "Expected fallback to the primary session"
            );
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
    app.drop_paths(vec![src.clone()]);
    wait(&mut app, |a| {
        matches!(a.jobs[index].status, Status::Conflict(_))
    })?;
    app.resolve(index, Policy::Replace, None);
    wait(&mut app, |a| {
        a.jobs[index].progress.bytes.load(Relaxed) >= 5 * 1024 * 1024
    })?;
    app.connection.as_ref().unwrap().abort();
    data.extend_from_slice(b"new ending");
    fs::write(&src, &data)?;
    wait(&mut app, |a| a.jobs[index].restart_required)?;
    ensure!(matches!(app.jobs[index].status, Status::Failed(_)));
    ensure!(fs::read(&server)? == b"keep this version");
    let partial = PathBuf::from(app.jobs[index].task.partial()?.location().label());
    ensure!(partial.exists());
    app.retry(index, true);
    wait(&mut app, |a| !a.busy() && !a.remote.loading)?;
    ensure!(matches!(app.jobs[index].status, Status::Done));
    ensure!(fs::read(server)? == data && !partial.exists());
    println!("changed source preserved original until explicit restart");
    Ok(())
}
