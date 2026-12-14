use super::*;
use crate::{
    remote::Remote,
    transfer::{Engine, Node, Policy, Transfer},
};
use std::sync::Arc;
use tokio::sync::Semaphore;

#[tokio::test]
#[ignore = "independent loopback servers launched by tests/protocols.py"]
async fn protocol_round_trip() -> Result<()> {
    for raw in std::env::var("ELSEWHERE_PROTOCOL_FIXTURES")?.split_whitespace() {
        let a = Address::parse(raw)?;
        ensure!(a.hostname == "127.0.0.1", "Expected a local test fixture");
        println!("Testing {}", a.protocol.label());
        let (client, _) = Remote::open(
            &a.session,
            false,
            Arc::new(|q| {
                let answer = match q.question {
                    Question::Insecure => Answer::AllowInsecure,
                    Question::Account { .. } => Answer::Secret("fixture".to_owned().into()),
                    _ => panic!("Unexpected question"),
                };
                let _ = q.respond.send(answer);
            }),
        )
        .await?;
        let root = Node::Remote(a.session.clone(), "/".into());
        let a_session = a.session.clone();
        let engine = Engine {
            pool: [(a.session, Arc::new(client))].into(),
            slots: Arc::new(Semaphore::new(4)),
        };
        let folder = root.child("data set")?;
        folder.create_dir(&engine.pool).await?;
        assert_eq!(
            folder.stamp(&engine.pool).await?.unwrap().kind,
            Kind::Folder
        );
        let temp = tempfile::tempdir()?;
        let source = temp.path().join("input");
        let output = temp.path().join("output");
        let kib = if a.protocol == Protocol::S3 {
            9 * 1024
        } else {
            384
        };
        let payload = vec![0x4f; kib * 1024 + 15];
        std::fs::write(&source, &payload)?;
        let dest = folder.child("notes #1.txt")?;
        let mut job = Transfer::new(Node::Local(source.clone()), dest.clone(), Kind::File);
        if matches!(a.protocol, Protocol::Ftp | Protocol::Ftps) {
            let prefix = temp.path().join("prefix");
            std::fs::write(&prefix, &payload[..8193])?;
            let seed = Transfer::new(Node::Local(prefix), job.partial()?, Kind::File);
            seed.run(engine.clone(), Arc::default()).await?;
            job.resume = true;
        }
        let progress = Arc::new(Progress::default());
        progress.configure(true, None);
        job.run(engine.clone(), progress.clone()).await?;
        assert!(progress.digest.get().is_some());
        if job.resume {
            assert_eq!(
                progress.reused.load(std::sync::atomic::Ordering::Relaxed),
                8193
            );
        }
        job.resume = false;
        assert!(job.run(engine.clone(), Arc::default()).await.is_err());
        assert_eq!(folder.list(&engine.pool).await?[0].name, "notes #1.txt");
        std::fs::write(&source, b"new contents")?;
        job.policy = Policy::Replace;
        job.run(engine.clone(), Arc::default()).await?;
        let get = Transfer::new(dest.clone(), Node::Local(output.clone()), Kind::File);
        get.run(engine.clone(), Arc::default()).await?;
        assert_eq!(std::fs::read(output)?, b"new contents");
        dest.remove_file(&engine.pool).await?;
        assert!(folder.list(&engine.pool).await?.is_empty());
        std::fs::write(&source, b"")?;
        let progress = Arc::new(Progress::default());
        progress.configure(true, None);
        job.run(engine.clone(), progress).await?;
        assert_eq!(dest.file(&engine.pool).await?.size, 0);
        // An empty file made in place, as New file does, and never over another.
        let made = folder.child("empty.txt")?;
        crate::files::edit(
            &folder.location(),
            engine.pool.get(a_session.as_str()).map(Arc::as_ref),
            crate::files::Edit::NewFile("empty.txt".into()),
        )
        .await?;
        assert_eq!(made.file(&engine.pool).await?.size, 0);
        assert!(
            client_for(&engine)?
                .create("/data set/empty.txt")
                .await
                .is_err()
        );
        made.remove_file(&engine.pool).await?;
        let remote = engine.pool.values().next().unwrap();
        let delete = crate::files::edit(
            &root.location(),
            Some(remote),
            crate::files::Edit::Delete("data set".into(), Kind::Folder),
        )
        .await;
        if a.protocol == Protocol::WebDav {
            assert!(delete.is_err());
            assert!(dest.stamp(&engine.pool).await?.is_some());
            dest.remove_file(&engine.pool).await?;
            assert!(
                client_for(&engine)?
                    .remove("/data set", true)
                    .await
                    .is_err()
            );
        } else {
            delete?;
            assert!(folder.stamp(&engine.pool).await?.is_none());
        }
    }
    Ok(())
}

fn client_for(engine: &Engine) -> Result<&Storage> {
    engine
        .pool
        .values()
        .next()
        .and_then(|s| s.storage())
        .context("Missing protocol fixture")
}
