//! Run with cargo test --release performance:: -- --ignored --nocapture --test-threads=1
//! Local fixtures by default. WAN benchmarks require an explicit target in wan.sh.
use anyhow::Result;
use engine::{
    compare::{self, Visibility},
    remote::Remote,
    transfer::{Engine, Node, PARALLEL_FILES, Pool, Transfer},
};
use explorer::{Entry, Folder, Kind, Location, folder::Nav};
use std::{fs, hint::black_box, sync::Arc, time::Instant};
use tokio::{process::Command, sync::Semaphore};

fn time(name: &str, count: u32, mut run: impl FnMut()) {
    let mut samples = [0.; 7];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..count {
            run();
        }
        *sample = start.elapsed().as_secs_f64() * 1e6 / f64::from(count);
    }
    samples.sort_by(f64::total_cmp);
    println!("{name} median {:.3} us", samples[3]);
}

#[test]
#[ignore = "performance measurement"]
fn pane() {
    let path = Location::Remote("/".into());
    let mut pane = Folder::new(path.clone());
    let entries: Vec<_> = (0..25_000)
        .map(|i| Entry {
            size: i,
            ..Entry::new(format!("Photo-{i:05}.jpg"), Kind::File)
        })
        .collect();
    let parent = Location::Remote("/photos".into());
    pane.supply(parent.clone(), Ok(entries.clone()));
    assert_eq!(pane.branch_order(&parent).unwrap().len(), entries.len());
    time("Read ordered parent column, 25k", 5000, || {
        black_box(pane.branch_order(black_box(&parent)));
    });
    pane.loaded(Nav::Go, path, entries);
    time("Select 25k and total bytes", 40, || {
        let p = black_box(&mut pane);
        p.clear_selection();
        p.select_all();
        assert_eq!(black_box(&*p).selected_bytes(), 312_487_500);
    });
    time("Filter 25k, type 5 characters then clear", 8, || {
        for query in ["1", "12", "123", "1234", "12345", ""] {
            pane.search = query.into();
            pane.filter();
            black_box(&pane.visible);
        }
    });
    time("Reverse name order, 25k", 8, || {
        pane.descending = !pane.descending;
        pane.sort();
        black_box(&pane.entries);
    });
}

#[test]
#[ignore = "performance measurement with 50,001 temporary files"]
fn sidebar_search() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    fs::write(root.join("Budget.csv"), [])?;
    for i in 0..100 {
        let dir = root.join(format!("project{i:03}"));
        fs::create_dir(&dir)?;
        for j in 0..500 {
            fs::write(dir.join(format!("Budget forecast {i:03}-{j:03}.csv")), [])?;
        }
    }
    let mut app = crate::model::Model::for_test();
    let side = app.folders.active;
    app.pane_mut(side).loaded(
        Nav::Go,
        Location::Local(root.into()),
        engine::files::read_local(root, false)?,
    );
    for (text, count) in [
        ("Budget", 50_001),
        ("Budget forecast 023", 500),
        ("Budget forecast 023-041", 1),
    ] {
        let start = Instant::now();
        let mut first = None;
        app.find(side, text.to_owned());
        loop {
            app.update();
            let search = app.search.as_ref().unwrap();
            if first.is_none() && !search.rows.is_empty() {
                first = Some(start.elapsed());
            }
            if let Some(result) = &search.result {
                let elapsed = start.elapsed();
                assert!(result.is_ok(), "{result:?}");
                assert_eq!(search.rows.len(), count);
                println!(
                    "{text:?} first {:?}, all {count} in {elapsed:?}",
                    first.unwrap()
                );
                break;
            }
            assert!(start.elapsed().as_secs() < 30);
            std::thread::sleep(std::time::Duration::from_micros(100));
        }
    }
    Ok(())
}

async fn session(delay: u32, root: &std::path::Path) -> Result<Engine> {
    let server =
        std::env::var_os("SFTP_SERVER").unwrap_or_else(|| "/usr/lib/openssh/sftp-server".into());
    let mut command = if delay == 0 {
        Command::new(server)
    } else {
        let mut python = Command::new("python3");
        python
            .args(["-c", include_str!("delay.py")])
            .arg(server)
            .arg(delay.to_string());
        python
    };
    command.current_dir(root);
    let (remote, _) = Remote::start(command).await?;
    Ok(Engine {
        pool: Pool::from([("local".to_owned(), Arc::new(remote))]),
        slots: Arc::new(Semaphore::new(PARALLEL_FILES)),
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
#[ignore = "requires local OpenSSH sftp-server and Python 3"]
async fn sftp() -> Result<()> {
    for delay in [0, 40] {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let engine = session(delay, root).await?;
        let local = |s: &str| Node::Local(root.join(s));
        let remote = |s: &str| Node::Remote("local".into(), root.join(s).to_str().unwrap().into());
        let mut bytes = vec![0; 16 * 1024 * 1024];
        fastrand::Rng::with_seed(42).fill(&mut bytes);
        fs::write(root.join("source"), &bytes)?;
        fs::create_dir(root.join("tree"))?;
        fs::create_dir(root.join("links"))?;
        for i in 0..48 {
            fs::write(root.join(format!("tree/f{i}")), &bytes[i..i + 4096])?;
            std::os::unix::fs::symlink("../source", root.join(format!("links/{i}")))?;
        }
        for run in 0..3 {
            let blob = format!("blob-{run}");
            let tree = format!("tree-{run}");
            let download = format!("out-{run}");
            for (name, from, to, kind) in [
                ("upload", local("source"), remote(&blob), Kind::File),
                ("download", remote(&blob), local(&download), Kind::File),
                ("folder", local("tree"), remote(&tree), Kind::Folder),
            ] {
                let start = Instant::now();
                Transfer::new(from, to, kind)
                    .run(engine.clone(), Arc::default())
                    .await?;
                println!(
                    "rtt={delay} {name} {:.2} ms",
                    start.elapsed().as_secs_f64() * 1e3
                );
            }
            assert_eq!(fs::read(root.join(&blob))?, bytes);
            assert_eq!(fs::read(root.join(download))?, bytes);
            let start = Instant::now();
            let plan = compare::scan(
                local("tree"),
                remote(&tree),
                engine.pool.clone(),
                Visibility::default(),
            )
            .await?;
            println!(
                "rtt={delay} compare {:.2} ms",
                start.elapsed().as_secs_f64() * 1e3
            );
            assert!(plan.rows.is_empty());
            assert_eq!(plan.matching_roots, 48);
            let start = Instant::now();
            let (_, rows) = engine::files::list(
                &Location::Remote("links".into()),
                Some(&engine.pool["local"]),
            )
            .await?;
            println!(
                "rtt={delay} links {:.2} ms targets={}",
                start.elapsed().as_secs_f64() * 1e3,
                rows.iter().filter(|r| r.target.is_some()).count()
            );
            assert_eq!(rows.len(), 48);
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
mod encrypted;

#[cfg(target_os = "linux")]
mod wan;

#[cfg(target_os = "linux")]
mod disconnect;

#[test]
#[ignore = "performance measurement"]
fn incoming() {
    use crate::model::{Job, Jobs};
    let root = Node::Remote("studio".into(), "/".into());
    let other = Node::Remote("elsewhere".into(), "/".into());
    let mut list = Jobs::from(
        (0..25_000)
            .map(|i| {
                Job::new(Transfer::new(
                    Node::Local(format!("data-{i}").into()),
                    root.child(&format!("data-{i}")).unwrap(),
                    Kind::File,
                ))
            })
            .collect::<Vec<_>>(),
    );
    time("Scan 25k pending jobs for an unrelated folder", 40, || {
        black_box(list.iter().filter(|job| job.task.to.within(&other)).count());
    });
    assert!(list.incoming(&other, 8).is_empty());
    assert_eq!(list.incoming(&root, 8).len(), 8);
    time(
        "Look up both front folders among 25k pending jobs",
        2000,
        || {
            black_box(list.incoming(&other, 8));
            black_box(list.incoming(&root, 8));
        },
    );
}
