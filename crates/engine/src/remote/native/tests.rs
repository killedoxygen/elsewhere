//! Exercise the real SSH handshake, SFTP framing and session teardown with
//! in-memory streams. No accounts, external executables or network required.
use super::*;
use explorer::Kind;
mod fixture;
use fixture::{Fixture, server_config};
use russh::{
    keys::{PrivateKey, ssh_key::private::Ed25519Keypair},
    server,
};
use std::sync::Mutex;

async fn session(
    dir: &std::path::Path,
    seed: u8,
    questions: &Arc<Mutex<Vec<&'static str>>>,
    password: Option<&'static str>,
) -> Result<(Remote, oneshot::Receiver<()>)> {
    let questions = questions.clone();
    let ui = Prompter {
        endpoint: "alice@fixture.invalid:22".into(),
        send: Arc::new(move |q| {
            let mut history = questions.lock().unwrap();
            let reply = match q.question {
                Question::Verify { fingerprint, .. } => {
                    assert!(fingerprint.starts_with("SHA256:"));
                    history.push("verify");
                    if password.is_none() {
                        return;
                    }
                    Answer::Trust
                }
                Question::Login { password: true, .. } => {
                    history.push("login");
                    Answer::Secret(password.unwrap().to_string().into())
                }
                _ => panic!("Unexpected question"),
            };
            let _ = q.respond.send(reply);
        }),
    };
    start(dir, seed, ui).await
}

async fn start(
    dir: &std::path::Path,
    seed: u8,
    ui: Prompter,
) -> Result<(Remote, oneshot::Receiver<()>)> {
    let (a, b) = tokio::io::duplex(64 * 1024);
    tokio::spawn(async move {
        if let Ok(ssh) = server::run_stream(server_config(seed), b, Fixture::default()).await {
            let _ = ssh.await;
        }
    });
    timeout(
        Duration::from_secs(5),
        handshake(a, Trust::fixture(dir), "alice", ui, None),
    )
    .await?
}

#[tokio::test]
async fn selected_encrypted_key_and_interactive_login() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let key = PrivateKey::from(Ed25519Keypair::from_seed(&[9; 32]));
    let path = dir.path().join("test.pem");
    russh::keys::encode_pkcs8_pem_encrypted(
        &key,
        b"local-only",
        1000,
        std::fs::File::create(&path)?,
    )?;
    for interactive in [false, true] {
        let path = path.clone();
        let ui = Prompter {
            endpoint: "alice@fixture.invalid:22".into(),
            send: Arc::new(move |q| {
                let answer = match q.question {
                    Question::Verify { .. } => Answer::Trust,
                    Question::Login {
                        interactive: true, ..
                    } if interactive => Answer::Interactive,
                    Question::Login { key: true, .. } if !interactive => Answer::Key(path.clone()),
                    Question::Passphrase(name) if name == "test.pem" => {
                        Answer::Secret("local-only".to_owned().into())
                    }
                    Question::Interactive { label, instruction } => {
                        assert_eq!(instruction, "Confirm this login");
                        Answer::Secret(
                            match label.as_str() {
                                "First" => "one",
                                "Second" => "two",
                                _ => panic!("Unexpected server question"),
                            }
                            .to_owned()
                            .into(),
                        )
                    }
                    _ => panic!("Unexpected question"),
                };
                let _ = q.respond.send(answer);
            }),
        };
        let (remote, exit) = start(dir.path(), 1, ui).await?;
        assert_eq!(remote.home().await?, "/studio");
        drop(remote);
        timeout(Duration::from_secs(2), exit).await??;
    }
    Ok(())
}

#[tokio::test]
async fn recovery_detects_an_alias_repointed_to_a_different_identity() -> Result<()> {
    use crate::transfer::{Node, Pool, Transfer};
    let task = Transfer::new(
        Node::Local("input".into()),
        Node::Remote("studio".into(), "/dest".into()),
        Kind::File,
    );
    let mut pool = Pool::new();
    let mut routes = Vec::new();
    for seed in [1, 2] {
        let dir = tempfile::tempdir()?;
        let (client, _) = session(dir.path(), seed, &Arc::default(), Some("fixture")).await?;
        pool.insert("studio".into(), Arc::new(client));
        routes.push(task.route(&pool).expect("a connected host has a route"));
        assert_eq!(task.route(&pool), routes.last().copied());
    }
    assert_ne!(routes[0], routes[1]);
    Ok(())
}

#[tokio::test]
async fn built_in_round_trip_and_identity_lifecycle() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let dir = directory.path();
    let prompts = Arc::new(Mutex::new(Vec::new()));
    let canceled = session(dir, 1, &prompts, None).await.err().unwrap();
    assert!(canceled.is::<LoginStopped>(), "{canceled:#}");
    assert_eq!(std::fs::read_dir(dir)?.count(), 0);
    for _ in 0..2 {
        let (remote, exit) = session(dir, 1, &prompts, Some("fixture")).await?;
        assert_eq!(remote.transport(), super::super::Transport::BuiltIn);
        assert_eq!(remote.home().await?, "/studio");
        assert_eq!(remote.sftp()?.read_dir(".").await?.count(), 1);
        let payload = vec![0x4d; 192 * 1024 + 15];
        remote.sftp()?.write("test", &payload).await?;
        assert_eq!(remote.sftp()?.read("test").await?, payload);
        remote.abort();
        timeout(Duration::from_secs(2), exit).await??;
        assert!(remote.closed());
    }
    let mismatch = session(dir, 2, &prompts, Some("fixture"))
        .await
        .err()
        .unwrap();
    assert!(mismatch.is::<LoginStopped>(), "{mismatch:#}");
    assert!(
        mismatch
            .to_string()
            .contains("Host key verification failed")
    );
    let rejected = session(dir, 1, &prompts, Some("incorrect"))
        .await
        .err()
        .unwrap();
    assert!(rejected.is::<LoginStopped>(), "{rejected:#}");
    assert_eq!(
        *prompts.lock().unwrap(),
        ["verify", "verify", "login", "login", "login"]
    );
    Ok(())
}

/// Only used by tests/builtin-smoke.sh. Bind to a fresh loopback port and
/// serve a single synthetic directory. No shell or access to the filesystem.
#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "fixture for the Linux GUI test"]
async fn serve_builtin_smoke() -> Result<()> {
    let Some(ready) = std::env::var_os("ELSEWHERE_FIXTURE_READY") else {
        return Ok(());
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    std::fs::write(&ready, listener.local_addr()?.to_string())?;
    let (stream, _) = timeout(Duration::from_secs(30), listener.accept()).await??;
    let session = server::run_stream(server_config(1), stream, Fixture::default()).await?;
    let _ = timeout(Duration::from_secs(45), session).await?;
    Ok(())
}

/// Check interoperability against a second implementation. Only sshd runs
/// here. Its stdio is the SSH wire, with ephemeral fixture keys and no socket.
#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires Linux, ssh-keygen and sshd"]
async fn openssh_server_accepts_builtin_client() -> Result<()> {
    use std::process::Stdio;
    use tokio::process::Command;

    // The test server requires private ownership of all key file ancestors.
    let directory = tempfile::tempdir_in(dirs::home_dir().unwrap())?;
    let root = directory.path();
    let setup = Command::new("bash")
        .args([
            "-ec",
            r#"
        root=$1
        source "$2" "$root"
        printf '%s' "$sshd"
    "#,
            "fixture",
        ])
        .arg(root)
        // The fixture is shared with the GUI tests at the top of the repository.
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/openssh-fixture.sh"
        ))
        .output()
        .await?;
    anyhow::ensure!(
        setup.status.success(),
        "{}",
        String::from_utf8_lossy(&setup.stderr)
    );
    let mut server = Command::new(String::from_utf8(setup.stdout)?)
        .args(["-i", "-f"])
        .arg(root.join("sshd_config"))
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let stream = tokio::io::join(server.stdout.take().unwrap(), server.stdin.take().unwrap());
    let key = root.join("client");
    let user = whoami::username()?;
    let ui = Prompter {
        endpoint: format!("{user}@fixture.invalid:22"),
        send: Arc::new(move |q| {
            assert!(
                matches!(q.question, Question::Login { key: true, .. }),
                "Expected key selection after known_hosts match"
            );
            let _ = q.respond.send(Answer::Key(key.clone()));
        }),
    };
    let (remote, exit) = timeout(
        Duration::from_secs(10),
        handshake(stream, Trust::fixture(root), &user, ui, None),
    )
    .await??;
    assert_eq!(remote.home().await?, root.join("remote").to_string_lossy());
    let payload = vec![0x6a; 512 * 1024 + 1];
    remote.sftp()?.write("data", &payload).await?;
    assert_eq!(std::fs::read(root.join("remote/data"))?, payload);
    assert_eq!(remote.sftp()?.read("data").await?, payload);
    let channels = remote.channels.as_ref().unwrap();
    let _extra = channels
        .prepare(Duration::from_millis(20), Arc::default())
        .await
        .context("extra SFTP channels")?;
    remote.abort();
    timeout(Duration::from_secs(2), exit).await??;
    timeout(Duration::from_secs(4), server.wait()).await??;
    Ok(())
}
