//! Timed copies use the production transfer engine over a real SSH connection.
//! The caller owns a fresh directory on each end and removes both on exit.
use super::*;
use anyhow::ensure;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
#[ignore = "use tests/performance/wan.sh with an explicit target"]
async fn workload() -> Result<()> {
    let Ok(host) = std::env::var("ELSEWHERE_WAN_HOST") else {
        return Ok(());
    };
    let root = PathBuf::from(std::env::var("ELSEWHERE_WAN_LOCAL")?);
    let dst = std::env::var("ELSEWHERE_WAN_DIR")?;
    ensure!(
        root.is_absolute()
            && root
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .starts_with("elsewhere-wan.")
    );
    ensure!(
        dst == root.join("remote").to_string_lossy()
            || dst
                .strip_prefix("/tmp/elsewhere-wan.")
                .is_some_and(|id| id.len() == 12 && id.bytes().all(|c| c.is_ascii_alphanumeric()))
    );
    let (session, _) = Remote::connect(&host).await?;
    let shared = std::env::var_os("ELSEWHERE_WAN_SHARED").is_some();
    if shared {
        ensure!(
            session.channels.is_none() && root.join("mux").exists(),
            "The configured OpenSSH socket must be preserved"
        );
    }
    session.home().await?;
    let session = Arc::new(session);
    let pool = Pool::from([(host.clone(), session.clone())]);
    let engine = Engine {
        pool,
        slots: Arc::new(Semaphore::new(PARALLEL_FILES)),
    };
    let local = |name: &str| Node::Local(root.join(name));
    let remote = |name: &str| Node::Remote(host.clone(), format!("{dst}/{name}"));
    let folder = Node::Remote(host.clone(), dst.clone());
    ensure!(
        folder.list(&engine.pool).await?.is_empty(),
        "Expected an empty test directory"
    );
    let start = Instant::now();
    for _ in 0..5 {
        ensure!(folder.stamp(&engine.pool).await?.is_some());
    }
    println!("wan rtt {:.3}", start.elapsed().as_secs_f64() * 200.);

    let mut rng = fastrand::Rng::with_seed(220);
    if let Ok(n) = std::env::var("ELSEWHERE_WAN_FILES") {
        let files = n.parse::<usize>()?;
        let dirs = std::env::var("ELSEWHERE_WAN_DIRS").map_or(Ok(0), |s| s.parse::<usize>())?;
        ensure!((1..=16_384).contains(&files) && dirs <= files);
        let mut bytes = vec![0; files + 4096];
        rng.fill(&mut bytes);
        let name = |i: usize| match dirs {
            0 => i.to_string(),
            _ => format!("{}/{i}", i % dirs),
        };
        fs::create_dir(root.join("files"))?;
        for dir in 0..dirs {
            fs::create_dir(root.join("files").join(dir.to_string()))?;
        }
        for i in 0..files {
            fs::write(root.join("files").join(name(i)), &bytes[i..i + 4096])?;
        }
        let verify = std::env::var_os("ELSEWHERE_WAN_VERIFY").is_some();
        for (label, from, to) in [
            ("small", local("files"), remote("files")),
            ("tree", remote("files"), local("copies")),
        ] {
            let meter = Arc::new(engine::transfer::Progress::default());
            meter.configure(verify, None);
            let transfer = Transfer::new(from, to, Kind::Folder);
            let start = Instant::now();
            transfer.run(engine.clone(), meter.clone()).await?;
            report(label, start);
            if verify {
                ensure!(meter.verified.load(Relaxed) == files as u64);
            }
        }
        let start = Instant::now();
        let plan = compare::scan(
            local("files"),
            remote("files"),
            engine.pool,
            Default::default(),
        )
        .await?;
        report("verify", start);
        ensure!(
            plan.rows.is_empty() && plan.matching_roots == if dirs == 0 { files } else { dirs }
        );
        for i in 0..files {
            ensure!(fs::read(root.join("copies").join(name(i)))? == bytes[i..i + 4096]);
        }
        return Ok(());
    }
    let mib: usize = std::env::var("ELSEWHERE_WAN_MIB").map_or(Ok(64), |s| s.parse())?;
    ensure!((1..=512).contains(&mib));
    let mut bytes = vec![0; mib * 1024 * 1024];
    rng.fill(&mut bytes);
    // Hash outside the timed interval. The engine's own readback is timed.
    let expected =
        std::env::var_os("ELSEWHERE_WAN_VERIFY").map(|_| format!("{:x}", Sha256::digest(&bytes)));
    let meter = || {
        let progress = Arc::new(engine::transfer::Progress::default());
        progress.configure(expected.is_some(), None);
        progress
    };
    let check = |progress: &engine::transfer::Progress, count: u64| -> Result<()> {
        if let Some(expected) = &expected {
            ensure!(progress.verified.load(Relaxed) == count);
            if count == 1 {
                ensure!(progress.digest.get() == Some(expected));
            }
        }
        Ok(())
    };
    // Populate the remote directory outside the measured interval. Both
    // paths must belong to this runner's disposable server.
    if std::env::var_os("ELSEWHERE_WAN_SERVER_COPY").is_some() {
        ensure!(host == "fixture" && dst == root.join("remote").to_string_lossy());
        fs::write(root.join("remote/payload"), &bytes)?;
        let task = Transfer::new(remote("payload"), remote("copy"), Kind::File);
        let progress = meter();
        let start = Instant::now();
        task.run(engine, progress.clone()).await?;
        report("copy", start);
        check(&progress, 1)?;
        ensure!(progress.bytes.load(Relaxed) == bytes.len() as u64);
        for path in ["remote/payload", "remote/copy"] {
            ensure!(fs::read(root.join(path))? == bytes);
        }
        return Ok(());
    }

    // A previous upload warms both TCP and the auxiliary SFTP channels.
    // Seed a file on the isolated server directly to measure the first copy.
    if std::env::var_os("ELSEWHERE_WAN_COLD").is_some() {
        ensure!(host == "fixture" && dst == root.join("remote").to_string_lossy());
        fs::write(root.join("remote/payload"), &bytes)?;
        let task = Transfer::new(remote("payload"), local("out"), Kind::File);
        let progress = meter();
        let start = Instant::now();
        task.run(engine, progress.clone()).await?;
        report("cold", start);
        check(&progress, 1)?;
        ensure!(fs::read(root.join("out"))? == bytes);
        return Ok(());
    }
    fs::write(root.join("payload"), &bytes)?;
    fs::create_dir(root.join("files"))?;
    for i in 0..96 {
        fs::write(root.join(format!("files/{i}")), &bytes[i..i + 4096])?;
    }
    for (name, src, dest, kind) in [
        ("up", local("payload"), remote("payload"), Kind::File),
        ("down", remote("payload"), local("out"), Kind::File),
        ("small", local("files"), remote("files"), Kind::Folder),
    ] {
        let start = Instant::now();
        let progress = meter();
        let task = Transfer::new(src, dest, kind);
        let copy = task.run(engine.clone(), progress.clone());
        if kind == Kind::File && std::env::var_os("ELSEWHERE_WAN_INTERACTIVE").is_some() {
            let mut timings = Vec::new();
            tokio::select! {
                result = copy => result?,
                result = probe(&folder, &engine.pool, &progress, &mut timings) => result?,
            }
            report(name, start);
            println!("{name} metadata responses in ms {timings:.2?}");
        } else {
            copy.await?;
            report(name, start);
        }
        check(&progress, if kind == Kind::File { 1 } else { 96 })?;
        if name == "up" && (shared || std::env::var_os("ELSEWHERE_WAN_LIMITED").is_some()) {
            ensure!(
                !progress.striped.load(Relaxed),
                "Expected single-channel fallback"
            );
        }
    }
    ensure!(fs::read(root.join("out"))? == bytes);
    let start = Instant::now();
    let plan = compare::scan(
        local("files"),
        remote("files"),
        engine.pool.clone(),
        Default::default(),
    )
    .await?;
    report("verify", start);
    ensure!(plan.rows.is_empty() && plan.matching_roots == 96);
    let mut resume = Transfer::new(remote("payload"), local("continued"), Kind::File);
    let Node::Local(part) = resume.partial()? else {
        unreachable!()
    };
    fs::write(part, &bytes[..bytes.len() / 2])?;
    resume.resume = true;
    let progress = meter();
    let start = Instant::now();
    resume.run(engine.clone(), progress.clone()).await?;
    report("resume", start);
    check(&progress, 1)?;
    ensure!(progress.reused.load(Relaxed) == bytes.len() as u64 / 2);
    ensure!(fs::read(root.join("continued"))? == bytes);
    let download = Transfer::new(remote("files"), local("copies"), Kind::Folder);
    let progress = meter();
    let start = Instant::now();
    download.run(engine, progress.clone()).await?;
    report("tree", start);
    check(&progress, 96)?;
    for i in 0..96 {
        ensure!(fs::read(root.join(format!("copies/{i}")))? == bytes[i..i + 4096]);
    }
    Ok(())
}

fn report(name: &str, start: Instant) {
    println!("wan {name} {:.3}", start.elapsed().as_secs_f64() * 1e3);
}

// Exercise metadata traffic on the primary channel during a bulk transfer.
// Poll both concurrently so a delayed stat never pauses the copy itself.
async fn probe(
    folder: &Node,
    pool: &Pool,
    progress: &engine::transfer::Progress,
    times: &mut Vec<f64>,
) -> Result<()> {
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        if progress.bytes.load(Relaxed) > 0 {
            let start = Instant::now();
            ensure!(folder.stamp(pool).await?.is_some());
            times.push(start.elapsed().as_secs_f64() * 1e3);
        }
    }
}
