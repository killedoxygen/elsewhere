//! Exercise the real event loop, queue, disk, host config, ssh and sshd. No artificial latency.
use explorer::Kind;
#[path = "recovery.rs"]
mod recovery;
use crate::model::PaneId;
use crate::{
    launch::Launch,
    model::{Comparison, Model, Status},
};
use anyhow::{Result, ensure};
use engine::transfer::Node;
use std::{fs, hint::black_box, path::PathBuf, process::Command, time::Instant};

#[test]
#[ignore = "requires Linux, OpenSSH and sshd"]
fn workload() -> Result<()> {
    let Some(root) = std::env::var_os("ELSEWHERE_TEST_ROOT") else {
        let status = Command::new("bash")
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/performance/encrypted.sh"
            ))
            .arg(std::env::current_exe()?)
            .status()?;
        ensure!(status.success(), "encrypted benchmark failed");
        return Ok(());
    };
    let root = PathBuf::from(root);
    ensure!(
        root.file_name()
            .is_some_and(|s| s.to_string_lossy().starts_with("elsewhere-encrypted."))
            && std::env::var_os("HOME").as_deref() == Some(root.join("home").as_os_str())
            && std::env::var_os("XDG_CONFIG_HOME").as_deref()
                == Some(root.join("config").as_os_str())
            && root.join("bin/ssh").is_file(),
        "missing private OpenSSH fixture"
    );
    let local = root.join("small");
    let remote = root.join("remote");
    fs::create_dir(&local)?;
    let mut bytes = vec![0u8; 64 * 1024 * 1024];
    fastrand::Rng::with_seed(49).fill(&mut bytes);
    let source = root.join("payload");
    fs::write(&source, &bytes)?;
    const N: usize = 1024;
    for i in 0..N {
        fs::write(local.join(format!("data-{i}.txt")), &bytes[i..i + 4096])?;
    }
    let (wake, updates) = async_channel::bounded(1);
    let start = Instant::now();
    let mut app = Model::new(
        Launch {
            folder: Some(local.clone()),
            remote: Some("fixture".into()),
            error: None,
        },
        wake,
    )?;
    let wait = |app: &mut Model| -> Result<std::time::Duration> {
        let mut foreground = std::time::Duration::ZERO;
        while app.connecting()
            || app.busy()
            || app.pane(PaneId::FIRST).loading
            || app.pane(PaneId::SECOND).loading
            || matches!(app.comparison, Comparison::Loading { .. })
        {
            updates.recv_blocking()?;
            let tick = Instant::now();
            app.update();
            foreground += tick.elapsed();
        }
        ensure!(
            !app.pool.is_empty(),
            "connection failed: {:?}",
            app.folders.front(PaneId::SECOND).ask.error
        );
        ensure!(
            app.jobs.iter().all(|j| matches!(j.status, Status::Done)),
            "incomplete job"
        );
        Ok(foreground)
    };
    wait(&mut app)?;
    report("startup", start);
    let start = Instant::now();
    app.pane_mut(PaneId::FIRST).select_all();
    app.send(PaneId::FIRST);
    wait(&mut app)?;
    report("batch", start);
    assert_eq!(app.jobs.len(), N);
    assert_eq!(app.pane(PaneId::SECOND).visible.len(), N);
    for i in 0..N {
        assert_eq!(
            fs::read(remote.join(format!("data-{i}.txt")))?,
            &bytes[i..i + 4096]
        );
    }
    let start = Instant::now();
    app.compare();
    wait(&mut app)?;
    report("compare", start);
    let Some((plan, _)) = app.comparison.ready() else {
        anyhow::bail!("no plan")
    };
    assert!(plan.rows.is_empty() && plan.matching_roots == N);
    app.close_comparison();

    let start = Instant::now();
    let remote_folder = app.node(PaneId::SECOND).unwrap();
    app.drop_into(
        vec![(Node::Local(source), Kind::File)],
        remote_folder.clone(),
        false,
    );
    wait(&mut app)?;
    report("upload", start);
    let dest = root.join("out");
    fs::create_dir(&dest)?;
    let start = Instant::now();
    app.drop_into(
        vec![(remote_folder.child("payload")?, Kind::File)],
        Node::Local(dest.clone()),
        false,
    );
    wait(&mut app)?;
    report("download", start);
    assert_eq!(fs::read(dest.join("payload"))?, bytes);

    for i in 0..10_000 {
        fs::write(remote.join(format!("row-{i}.txt")), [])?;
    }
    let start = Instant::now();
    app.refresh(PaneId::SECOND);
    let foreground = wait(&mut app)?;
    report("browse", start);
    println!(
        "encrypted browsecpu {:.6} ms",
        foreground.as_secs_f64() * 1000.
    );
    assert_eq!(app.pane(PaneId::SECOND).visible.len(), N + 10_001);
    app.pane_mut(PaneId::SECOND).select_all();
    let start = Instant::now();
    app.refresh(PaneId::SECOND);
    let foreground = wait(&mut app)?;
    report("refresh", start);
    println!(
        "encrypted refreshcpu {:.6} ms",
        foreground.as_secs_f64() * 1000.
    );
    assert_eq!(app.pane(PaneId::SECOND).selected.len(), N + 10_001);
    app.compare();
    wait(&mut app)?;
    let start = Instant::now();
    for i in 0..1000 {
        app.tick(&[i], engine::Side::Right, false);
        black_box(app.comparison.ready());
    }
    report("ticks", start);
    let (_, table) = app.comparison.ready().unwrap();
    assert_eq!(table.totals(engine::Side::Right).count, 9001);

    // Time the same model calls used by the desktop against the live listing.
    let start = Instant::now();
    for _ in 0..1000 {
        let pane = app.pane_mut(PaneId::SECOND);
        pane.descending = !pane.descending;
        app.pane_mut(PaneId::SECOND).sort();
        black_box(app.pane(PaneId::SECOND).at(0));
    }
    report("reverse", start);
    let start = Instant::now();
    for _ in 0..1000 {
        let model = black_box(&app);
        assert!(!model.busy());
    }
    report("busy", start);
    let start = Instant::now();
    for _ in 0..50 {
        for query in ["2", "23", "234", "23", "2", ""] {
            app.pane_mut(PaneId::SECOND).search = query.into();
            app.pane_mut(PaneId::SECOND).filter();
            black_box(&app.pane(PaneId::SECOND).visible);
        }
    }
    report("filter", start);
    assert_eq!(app.pane(PaneId::SECOND).visible.len(), N + 10_001);
    let tree = root.join("tree");
    let other = remote.join("tree");
    for i in 0..192 {
        let nested = format!("folder-{i}/inner");
        fs::create_dir_all(tree.join(&nested))?;
        fs::create_dir_all(other.join(&nested))?;
        fs::write(tree.join(&nested).join("new"), b"new data")?;
    }
    let start = Instant::now();
    let plan = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(engine::compare::scan(
            Node::Local(tree),
            app.node(PaneId::SECOND).unwrap().child("tree")?,
            app.pool.clone(),
            Default::default(),
        ))?;
    report("tree", start);
    assert_eq!(plan.roots.len(), 192);
    assert_eq!(plan.rows.len(), 192);
    app.close_comparison();
    recovery::exercise(&mut app, &updates, &root)
}

fn report(name: &str, start: Instant) {
    println!(
        "encrypted {name} {:.6} ms",
        start.elapsed().as_secs_f64() * 1000.
    );
}
