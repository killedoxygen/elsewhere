use super::*;
use engine::{
    address::Request,
    book::{Book, sites::Site},
    remote::{
        Remote,
        native::{Answer, Prompt, Question},
    },
    store,
    transfer::PARALLEL_FILES,
};
use explorer::Location;
use std::{
    io::{BufRead, Read},
    path::Path,
    sync::Mutex,
};
use tokio::sync::Semaphore;
use zeroize::Zeroizing;

pub fn sites() -> Result<Vec<Site>> {
    let path = dirs::config_dir()
        .context("Missing settings directory")?
        .join("elsewhere/places.json");
    Ok(store::read::<Book>(&path)?.sites)
}

fn remote(input: &str) -> Result<Option<Request>> {
    if let Some(name) = input.strip_prefix('@') {
        let mut matches = sites()?
            .into_iter()
            .filter(|s| s.name.eq_ignore_ascii_case(name));
        let site = matches
            .next()
            .context("Unknown saved site. Run elsewhere sites.")?;
        ensure!(matches.next().is_none(), "Multiple sites have this name");
        return Request::parse(&site.address).map(Some);
    }
    if input.contains("://") {
        return Request::parse(input).map(Some);
    }
    Ok(None)
}

/// Canonicalize ancestors but preserve the final entry so link checks use lstat.
pub fn normalized(input: &str) -> Result<String> {
    ensure!(!input.is_empty(), "Missing path");
    if remote(input)?.is_some() {
        return Ok(input.to_owned());
    }
    let path = std::path::absolute(input)?;
    let path = match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if name != ".." => dunce::canonicalize(parent)?.join(name),
        _ => dunce::canonicalize(path)?,
    };
    Ok(path
        .to_str()
        .context("Local path must be valid UTF-8")?
        .to_owned())
}

pub struct Session {
    pub options: Options,
    pub engine: Engine,
    pub budget: Option<Arc<Bandwidth>>,
    pub files: Arc<FileLimit>,
}
impl Session {
    pub fn new(options: Options) -> Self {
        Self {
            budget: Bandwidth::new(options.limit_kib),
            files: FileLimit::new(options.max_files),
            options,
            engine: Engine {
                pool: Default::default(),
                slots: Arc::new(Semaphore::new(PARALLEL_FILES)),
            },
        }
    }
    pub async fn path(&mut self, input: &str) -> Result<Node> {
        let Some(request) = remote(input)? else {
            return Ok(Node::Local(normalized(input)?.into()));
        };
        let host = request.host;
        if !self.engine.pool.contains_key(&host) {
            ensure!(
                !self.options.password_stdin || self.engine.pool.is_empty(),
                "Use the keychain for commands with multiple remote accounts."
            );
            let remote = connect(&host, &self.options).await?;
            self.engine.pool.insert(host.clone(), Arc::new(remote));
        }
        let home = Location::Remote(self.engine.pool[&host].home().await?);
        let path = home.resolve(request.path.as_deref().unwrap_or("~"), &home);
        let Location::Remote(path) = path else {
            unreachable!()
        };
        ensure!(
            !path.split('/').any(|p| p == ".."),
            "Use a direct path without .."
        );
        let path = engine::remote::storage::canonical(&path)?;
        Ok(Node::Remote(host, path))
    }
    pub async fn folder(&self, root: &Node) -> Result<()> {
        ensure!(
            root.stamp(&self.engine.pool)
                .await?
                .is_some_and(|s| s.kind == Kind::Folder),
            "Expected an existing folder at {}",
            root.label()
        );
        Ok(())
    }
    pub fn disjoint(&self, a: &Node, b: &Node) -> Result<()> {
        let overlaps = |x: &Path, y: &Path| x.starts_with(y) || y.starts_with(x);
        let nested = match (a, b) {
            (Node::Local(x), Node::Local(y)) => overlaps(x, y),
            (Node::Remote(h, x), Node::Remote(k, y)) if h == k => {
                overlaps(Path::new(x), Path::new(y))
            }
            _ => false,
        };
        ensure!(!nested, "Source and destination folders overlap");
        Ok(())
    }
}

fn read_secret() -> Result<Zeroizing<String>> {
    let mut secret = Zeroizing::new(String::new());
    let count = std::io::stdin().lock().take(16385).read_line(&mut secret)?;
    ensure!(
        (1..=16384).contains(&count),
        "Expected one password line up to 16 KiB on stdin"
    );
    if secret.ends_with('\n') {
        secret.pop();
        if secret.ends_with('\r') {
            secret.pop();
        }
    }
    Ok(secret)
}

async fn connect(host: &str, opts: &Options) -> Result<Remote> {
    let options = opts.clone();
    let failure = Arc::new(Mutex::new(None));
    let reason = failure.clone();
    let secret = Mutex::new(if options.password_stdin {
        Some(read_secret()?)
    } else {
        None
    });
    let prompt: Prompt = Arc::new(move |challenge| {
        let answer = match challenge.question {
            Question::Insecure if options.allow_insecure => Ok(Answer::AllowInsecure),
            Question::Insecure => Err(
                "Cleartext connection refused. Select a protected protocol or pass --allow-insecure.",
            ),
            Question::Verify { .. } => {
                Err("Unrecognized server identity. Verify and trust this host in Elsewhere first.")
            }
            Question::Login {
                key: true,
                second_factor: false,
                ..
            } if options.key.is_some() => Ok(Answer::Key(options.key.clone().unwrap())),
            Question::Login {
                key: true,
                second_factor: false,
                ..
            } if options.agent_key.is_some() => Ok(Answer::Agent),
            Question::Identity(keys) => keys
                .iter()
                .position(|k| k.split_whitespace().last() == options.agent_key.as_deref())
                .map(Answer::Identity)
                .ok_or("The requested key is unavailable from the agent."),
            Question::Account {
                cleartext: false, ..
            }
            | Question::Login { password: true, .. }
                if options.keychain =>
            {
                Ok(Answer::Saved)
            }
            Question::Account { .. }
            | Question::Login { password: true, .. }
            | Question::Passphrase(_) => secret.lock().unwrap().take().map(Answer::Secret).ok_or(
                "No credential available. Use --key, --agent-key, --password-stdin or --keychain.",
            ),
            _ => Err("Interactive sign-in required. Open this site in Elsewhere."),
        };
        match answer {
            Ok(answer) => {
                let _ = challenge.respond.send(answer);
            }
            Err(err) => *reason.lock().unwrap() = Some(err),
        }
    });
    let result = Remote::open_native(host, prompt).await;
    if let Some(err) = failure.lock().unwrap().take() {
        anyhow::bail!(err)
    }
    Ok(result?.0)
}
