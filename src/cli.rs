//! Headless entry point. Plans and transfers use the same Rust types as GPUI.
mod recovery;
mod session;
mod sync;

use anyhow::{Context, Result, ensure};
use clap::{Args, Parser, Subcommand};
use engine::{
    search,
    transfer::{
        Bandwidth, Engine, FileLimit, Guard, Node, Policy, Progress, Transfer, permission_mode,
        permissions,
    },
};
use explorer::Kind;
use serde_json::{Value, json};
use session::Session;
use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering::Relaxed},
    time::Instant,
};

#[derive(Parser)]
#[command(
    version,
    about = "Open Elsewhere with [LOCAL_FOLDER] [ADDRESS], or run a command without a window.",
    after_help = "Use an absolute or relative local path, a protocol URL, or @SITE for a saved site.\nExamples: elsewhere . studio:~/files\n          elsewhere sync ./work sftp://sam@studio/~/work --dry-run"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
    #[command(flatten)]
    options: Options,
}
#[derive(Subcommand)]
enum Command {
    /// Copy a file or folder to an exact destination path.
    Copy {
        source: String,
        destination: String,
        #[arg(long)]
        replace: bool,
        /// Keep a file checkpoint. Repeat the command to verify and reuse a partial copy.
        #[arg(long)]
        resume: bool,
    },
    /// Compare two existing folders. Copy changes in one direction, never delete.
    Sync {
        #[command(flatten)]
        rule: sync::Rule,
        /// Create a reusable JSON rule. An existing file is never overwritten.
        #[arg(long)]
        save: Option<PathBuf>,
    },
    /// Run a saved JSON rule once, on an interval, or on local changes.
    Run {
        preset: PathBuf,
        /// Wait SECONDS between completed runs.
        #[arg(long,conflicts_with="watch",value_parser=clap::value_parser!(u64).range(1..=31536000))]
        every: Option<u64>,
        /// Watch the local source recursively and copy after changes settle.
        #[arg(long)]
        watch: bool,
        /// Stop after COUNT runs, including the first.
        #[arg(long,value_parser=clap::value_parser!(u64).range(1..))]
        runs: Option<u64>,
    },
    /// Recursively find names matching a quoted glob, without following links.
    Find {
        root: String,
        pattern: String,
        #[arg(long)]
        hidden: bool,
    },
    /// Set three octal permission digits on selected Unix or SFTP paths.
    Chmod {
        mode: String,
        /// Count and include descendants (also hidden files), skipping links.
        #[arg(long)]
        recursive: bool,
        #[arg(required = true)]
        paths: Vec<String>,
    },
    /// List saved sites.
    Sites,
}
#[derive(Args, Clone)]
struct Options {
    /// Write one JSON object per event to stdout.
    #[arg(long, global = true)]
    json: bool,
    /// Report proposed actions without changing the destination.
    #[arg(long, global = true)]
    dry_run: bool,
    /// Read back staged copies before publication and report SHA-256.
    #[arg(long, global = true)]
    verify: bool,
    /// Preserve modification dates on local and SFTP destinations.
    #[arg(long, global = true)]
    preserve_times: bool,
    /// Limit concurrent files, including descendants. Zero is automatic.
    #[arg(long, global = true, default_value_t = 0)]
    max_files: usize,
    /// Limit aggregate copy payload in KiB/s. Zero is unlimited.
    #[arg(long, global = true, default_value_t = 0)]
    limit_kib: u64,
    /// Use the saved OS credential for each protected endpoint.
    #[arg(long, global = true, conflicts_with = "password_stdin")]
    keychain: bool,
    /// Read one password or S3 secret from stdin for one remote account.
    #[arg(long, global = true)]
    password_stdin: bool,
    /// Allow a deliberately selected cleartext endpoint for this invocation.
    #[arg(long, global = true)]
    allow_insecure: bool,
    /// Sign in using this SSH private key.
    #[arg(long, global = true, conflicts_with = "agent_key")]
    key: Option<PathBuf>,
    /// Sign in using this exact SSH agent key fingerprint (SHA256:...).
    #[arg(long, global = true)]
    agent_key: Option<String>,
}

pub fn run_if_requested() -> Option<Result<()>> {
    let mut args = std::env::args_os().skip(1);
    let first = args.next()?;
    match first.to_str()? {
        flag if flag.starts_with('-') => (),
        "sites" => (),
        "copy" | "sync" | "find" | "chmod" | "run" if args.next().is_some() => (),
        _ => return None,
    }
    let cli = Cli::parse();
    Some(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(anyhow::Error::from)
            .and_then(|rt| rt.block_on(cli.execute())),
    )
}

impl Cli {
    async fn execute(self) -> Result<()> {
        let options = self.options;
        let mut session = Session::new(options.clone());
        match self.command {
            Command::Sites => {
                for site in session::sites()? {
                    options.event(
                        "site",
                        &site.name,
                        json!({"address":site.address,"production":site.production}),
                    );
                }
            }
            Command::Find {
                root,
                pattern,
                hidden,
            } => {
                let pattern = glob::Pattern::new(&pattern)?;
                let root = session.path(&root).await?;
                session.folder(&root).await?;
                search::find(
                    root,
                    &session.engine.pool,
                    pattern,
                    hidden,
                    |batch| {
                        for (node, e) in batch.hits {
                            options.event(
                                "match",
                                &node.label(),
                                json!({"bytes":e.size,"kind":e.kind}),
                            );
                        }
                        true
                    },
                    || false,
                )
                .await?;
            }
            Command::Chmod {
                paths,
                mode,
                recursive,
            } => {
                let octal = permission_mode(&mode)?;
                let mut selected = vec![];
                for path in paths {
                    let node = session.path(&path).await?;
                    node.check_permissions(&session.engine.pool).await?;
                    selected.push(node);
                }
                if recursive {
                    let root = selected[0].label();
                    let plan = permissions::Plan::prepare(selected, &session.engine.pool, || false)
                        .await?;
                    options.event("plan",&root,json!({"items":plan.count(),"changes":plan.changes(octal),"skipped":plan.skipped,"mode":mode}));
                    if !options.dry_run {
                        plan.apply(&session.engine.pool, octal).await?;
                    }
                    return Ok(());
                }
                for node in selected {
                    if !options.dry_run {
                        node.chmod(&session.engine.pool, octal).await?;
                    }
                    options.event("chmod", &node.label(), json!({"mode":mode}));
                }
            }
            Command::Copy {
                source,
                destination,
                replace,
                resume,
            } => {
                let from = session.path(&source).await?;
                let to = session.path(&destination).await?;
                ensure!(from != to, "Choose a different destination");
                let pool = &session.engine.pool;
                let src = from.stamp(pool).await?.context("Source does not exist")?;
                ensure!(
                    matches!(src.kind, Kind::File | Kind::Folder),
                    "Choose a file or folder"
                );
                if src.kind == Kind::Folder {
                    session.disjoint(&from, &to)?;
                }
                let mut job = Transfer::new(from, to, src.kind);
                let checkpoint = recovery::Recovery::prepare(
                    &mut job,
                    &src,
                    pool,
                    replace,
                    resume && !options.dry_run,
                )
                .await?;
                options
                    .execute_job(&session, job, checkpoint.is_some())
                    .await?;
                if let Some(checkpoint) = checkpoint {
                    checkpoint.finish()?;
                }
            }
            Command::Sync { mut rule, save } => {
                rule.prepare()?;
                rule.run(&mut session, save.as_deref()).await?;
            }
            Command::Run {
                preset,
                every,
                watch,
                runs,
            } => {
                let rule = sync::Rule::load(&preset)?;
                rule.repeat(&mut session, every, watch, runs).await?;
            }
        }
        Ok(())
    }
}
impl Options {
    fn event(&self, action: &str, path: &str, mut fields: Value) {
        if self.json {
            fields["event"] = json!(action);
            fields["path"] = json!(path);
            fields["dry_run"] = json!(self.dry_run);
            println!("{fields}");
        } else {
            let prefix = if self.dry_run { "[preview] " } else { "" };
            let details = if fields == json!({}) {
                String::new()
            } else {
                format!("  {fields}")
            };
            println!("{prefix}{action}  {path}{details}");
        }
    }
    async fn execute_job(&self, session: &Session, job: Transfer, checkpoint: bool) -> Result<()> {
        let source = job.from.label();
        let target = job.to.label();
        let action = if job.policy == Policy::Replace {
            "replace"
        } else {
            "copy"
        };
        if self.dry_run {
            self.event(action, &target, json!({"source":source}));
            return Ok(());
        }
        let progress = Arc::new(Progress::default());
        if checkpoint {
            progress.enable_checkpoints()
        }
        progress.configure(self.verify, session.budget.clone());
        progress.file_options(session.files.clone(), self.preserve_times);
        let start = Instant::now();
        job.run(session.engine.clone(), progress.clone())
            .await
            .with_context(|| format!("Could not copy {source} to {target}"))?;
        self.event(action,&target,json!({"source":source,"bytes":progress.bytes.load(Relaxed),
           "elapsed_ms":start.elapsed().as_millis(),"verified_files":progress.verified.load(Relaxed),
           "reused_bytes":progress.reused.load(Relaxed),"skipped":progress.skipped.load(Relaxed),"sha256":progress.digest.get()}));
        Ok(())
    }
}
