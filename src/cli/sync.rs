use super::*;
use engine::{
    Side,
    compare::{self, Difference, Scope, Visibility},
    transfer::file_limit,
};
use futures_util::{StreamExt, stream::FuturesUnordered};
use glob::Pattern;
use notify::{RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::{io::Write, path::Path, time::Duration};
use tokio::{sync::mpsc, time::Instant};

#[derive(Args, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rule {
    source: String,
    destination: String,
    /// Replace changed destination files. Without this, a conflict stops the plan.
    #[arg(long)]
    replace: bool,
    /// Include dotfiles and hidden entries.
    #[arg(long)]
    hidden: bool,
    /// Match a path relative to the source root. Repeat for more patterns.
    #[arg(long)]
    include: Vec<String>,
    /// Skip a matching path and its entire subtree. Takes priority over include.
    #[arg(long)]
    exclude: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Preset<T> {
    version: u8,
    rule: T,
}

fn patterns(values: &[String]) -> Result<Vec<Pattern>> {
    values
        .iter()
        .map(|s| Pattern::new(s).with_context(|| format!("Invalid pattern {s}")))
        .collect()
}

impl Rule {
    pub fn prepare(&mut self) -> Result<()> {
        self.source = session::normalized(&self.source)?;
        self.destination = session::normalized(&self.destination)?;
        Ok(())
    }
    pub fn load(path: &Path) -> Result<Self> {
        ensure!(
            path.metadata()?.len() <= 1024 * 1024,
            "Preset exceeds 1 MiB"
        );
        let mut preset: Preset<Self> = serde_json::from_slice(&std::fs::read(path)?)?;
        ensure!(preset.version == 1, "Unsupported preset version");
        preset.rule.prepare()?;
        Ok(preset.rule)
    }
    fn save(&self, path: &Path, from: &Node, to: &Node) -> Result<()> {
        let path = PathBuf::from(session::normalized(
            path.to_str().context("Unsupported preset path")?,
        )?);
        for node in [from, to] {
            if let Node::Local(root) = node {
                ensure!(
                    !path.starts_with(root),
                    "Save the rule outside the compared folders"
                );
            }
        }
        let mut file =
            tempfile::NamedTempFile::new_in(path.parent().context("Choose a filename")?)?;
        serde_json::to_writer_pretty(
            &mut file,
            &Preset {
                version: 1,
                rule: self,
            },
        )?;
        file.flush()?;
        file.as_file().sync_all()?;
        file.persist_noclobber(path)
            .context("Choose a new preset filename")?;
        Ok(())
    }
    pub async fn run(&self, ctx: &mut Session, save: Option<&Path>) -> Result<()> {
        let included = patterns(&self.include)?;
        let excluded = patterns(&self.exclude)?;
        let accept = |p: &str| included.is_empty() || included.iter().any(|g| g.matches(p));
        let from = ctx.path(&self.source).await?;
        let to = ctx.path(&self.destination).await?;
        ctx.disjoint(&from, &to)?;
        tokio::try_join!(ctx.folder(&from), ctx.folder(&to))?;
        let mut plan = compare::scan_filtered(
            from,
            to,
            ctx.engine.pool.clone(),
            Visibility {
                left: self.hidden,
                right: self.hidden,
            },
            |p, dir| !excluded.iter().any(|g| g.matches(p)) && (dir || accept(p)),
        )
        .await?;
        let mut conflicts = 0;
        for row in &mut plan.rows {
            row.source = None;
            if row.entry(Side::Left).is_none() || !accept(&row.relative) {
                continue;
            }
            match row.difference {
                Difference::Unsupported => {
                    ctx.options.event("unsupported", &row.relative, json!({}));
                    conflicts += 1;
                }
                Difference::Modified if !self.replace => {
                    ctx.options.event("conflict", &row.relative, json!({}));
                    conflicts += 1;
                }
                _ => row.source = Some(Side::Left),
            }
        }
        let jobs = plan.jobs(Scope::From(Side::Left));
        ctx.options.event(
            "plan",
            &self.destination,
            json!({"changes":jobs.len(),"conflicts":conflicts}),
        );
        if let Some(path) = save {
            self.save(path, &plan.left, &plan.right)?;
        }
        ensure!(
            ctx.options.dry_run || conflicts == 0,
            "Review conflicts before copying. Use --replace for changed files or --exclude to skip entries."
        );
        execute_plan(ctx, jobs).await
    }
    pub async fn repeat(
        &self,
        ctx: &mut Session,
        every: Option<u64>,
        watch: bool,
        runs: Option<u64>,
    ) -> Result<()> {
        ensure!(
            watch || every.is_some() || runs.is_none_or(|v| v == 1),
            "Choose --every or --watch for repeated runs"
        );
        let mut changes = if watch {
            let Node::Local(root) = ctx.path(&self.source).await? else {
                anyhow::bail!("Watching requires a local source")
            };
            ctx.folder(&Node::Local(root.clone())).await?;
            Some(Changes::start(&root)?)
        } else {
            None
        };
        for iteration in 1u64.. {
            self.run(ctx, None).await?;
            if runs == Some(iteration) {
                break;
            }
            if let Some(changes) = &mut changes {
                changes.next().await?;
            } else if let Some(delay) = every {
                tokio::time::sleep(Duration::from_secs(delay)).await;
            } else {
                break;
            }
        }
        Ok(())
    }
}

// Each plan row owns one destination and validates its own parent chain.
// On failure, stop admitting work but let every outstanding write settle.
async fn execute_plan(ctx: &Session, jobs: Vec<Transfer>) -> Result<()> {
    let limit = if ctx.options.dry_run {
        1
    } else {
        file_limit(&ctx.engine.pool)
    };
    let mut pending = FuturesUnordered::new();
    let mut jobs = jobs.into_iter();
    let mut failures = Vec::new();
    loop {
        while failures.is_empty()
            && pending.len() < limit
            && let Some(job) = jobs.next()
        {
            pending.push(ctx.options.execute_job(ctx, job, false));
        }
        let Some(result) = pending.next().await else {
            break;
        };
        if let Err(error) = result {
            failures.push(error);
        }
    }
    match failures.len() {
        0 => Ok(()),
        1 => Err(failures.pop().unwrap()),
        count => {
            use std::fmt::Write as _;
            let mut message = format!("{count} transfers failed.");
            for error in failures {
                write!(message, "\n{error:#}")?;
            }
            anyhow::bail!(message)
        }
    }
}

/// A capacity-one channel coalesces bursts. Changes during a copy still cause
/// another comparison. Reads performed by the comparison never trigger it.
struct Changes {
    _watch: notify::RecommendedWatcher,
    events: mpsc::Receiver<Instant>,
    errors: mpsc::Receiver<notify::Error>,
}
impl Changes {
    fn start(root: &Path) -> Result<Self> {
        let (tx, events) = mpsc::channel(1);
        let (fail, errors) = mpsc::channel(1);
        let mut watcher = notify::RecommendedWatcher::new(
            move |result: notify::Result<notify::Event>| match result {
                Ok(event) if !event.kind.is_access() => {
                    let _ = tx.try_send(Instant::now());
                }
                Err(e) => {
                    let _ = fail.try_send(e);
                }
                _ => (),
            },
            notify::Config::default().with_follow_symlinks(false),
        )?;
        watcher.watch(root, RecursiveMode::Recursive)?;
        Ok(Self {
            _watch: watcher,
            events,
            errors,
        })
    }
    async fn next(&mut self) -> Result<()> {
        let mut deadline = None;
        loop {
            let quiet = Instant::now() + Duration::from_millis(450);
            let wake = quiet.min(deadline.unwrap_or(quiet));
            tokio::select! {
                biased;
                err = self.errors.recv() => return Err(err.context("Folder watcher stopped")?.into()),
                _ = tokio::time::sleep_until(wake), if deadline.is_some() => return Ok(()),
                event = self.events.recv() => {
                    // Anchor the limit to the first change, even during a long sync.
                    let changed = event.context("Folder watcher stopped")?;
                    deadline.get_or_insert(changed + Duration::from_secs(2));
                }
            }
        }
    }
}

#[tokio::test]
async fn concurrent_failures_report_each_copy_that_failed() -> Result<()> {
    let root = tempfile::tempdir()?;
    let session = Session::new(Cli::try_parse_from(["elsewhere", "sites"])?.options);
    let jobs = ["missing-first", "missing-second"].map(|name| {
        Transfer::new(
            Node::Local(root.path().join(name)),
            Node::Local(root.path().join("out").join(name)),
            Kind::File,
        )
    });
    let error = execute_plan(&session, jobs.into()).await.unwrap_err();
    let message = format!("{error:#}");
    assert!(
        message.contains("missing-first") && message.contains("missing-second"),
        "{message}"
    );
    Ok(())
}
