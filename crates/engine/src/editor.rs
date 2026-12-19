//! Edit a private working copy. A save is a guarded transfer back to the original host.
use crate::transfer::{Fingerprint, Node, Pool};
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{io::AsyncReadExt, process::Command, runtime::Runtime};

const LIMIT: u64 = 64 * 1024 * 1024;

pub struct WorkingCopy {
    pub file: PathBuf,
    pub original: Node,
    pub saved: Fingerprint,
    pub route: Fingerprint,
    pub directory: tempfile::TempDir,
}

impl WorkingCopy {
    pub async fn prepare(original: Node, pool: &Pool) -> Result<Self> {
        ensure!(
            original.file(pool).await?.size <= LIMIT,
            "Use Download to edit files over 64 MB."
        );
        let mut bytes = Vec::new();
        original
            .reader(pool)
            .await?
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .await?;
        ensure!(
            bytes.len() as u64 <= LIMIT,
            "File exceeds the 64 MB editing limit."
        );
        ensure!(
            !bytes.iter().take(16384).any(|b| *b == 0),
            "Use Download to edit binary files."
        );
        let saved = Sha256::digest(&bytes).into();
        let cache = dirs::cache_dir()
            .context("No local cache folder")?
            .join("elsewhere")
            .join("Editing");
        tokio::fs::create_dir_all(&cache).await?;
        let directory = tempfile::Builder::new().prefix("edit-").tempdir_in(cache)?;
        explorer::validate_name(original.name())?;
        let file = directory.path().join(original.name());
        tokio::fs::write(&file, bytes).await?;
        let route = crate::transfer::Transfer::new(
            Node::Local(file.clone()),
            original.clone(),
            explorer::Kind::File,
        )
        .route(pool)
        .context("The original host disconnected.")?;
        Ok(Self {
            route,
            file,
            original,
            saved,
            directory,
        })
    }
}

fn start(command: &mut Command) -> std::io::Result<()> {
    let mut child = command.spawn()?;
    tokio::spawn(async move {
        let _ = child.wait().await;
    });
    Ok(())
}

pub fn launch(runtime: &Runtime, path: &Path, preference: Option<&str>) -> Result<()> {
    let _guard = runtime.enter();
    if let Some(editor) = preference {
        let literal = editor.trim_matches('"');
        let mut cmd = if Path::new(literal).is_file() {
            vec![literal.to_owned()]
        } else {
            shlex::split(editor).context("Check the quotes in the editor command")?
        }
        .into_iter();
        let program = cmd.next().context("Enter an editor command")?;
        return start(Command::new(program).args(cmd).arg(path))
            .context("Could not start the configured editor");
    }
    #[cfg(target_os = "macos")]
    {
        start(Command::new("open").arg("-e").arg(path))?;
        Ok(())
    }
    #[cfg(windows)]
    {
        start(&mut open::with_command(path, "notepad.exe").into())?;
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        if let Ok(visual) = std::env::var("VISUAL")
            && !visual.is_empty()
        {
            return launch(runtime, path, Some(&visual));
        }
        for editor in [
            "gnome-text-editor",
            "kate",
            "gedit",
            "mousepad",
            "xed",
            "pluma",
            "code",
        ] {
            if start(Command::new(editor).arg(path)).is_ok() {
                return Ok(());
            }
        }
        anyhow::bail!("Choose a text editor in Settings.")
    }
}

pub async fn watch(path: PathBuf, mut last: Fingerprint, notify: impl Fn(Fingerprint)) {
    let file = Node::Local(path);
    let pool = Pool::new();
    let mut stamp = None;
    loop {
        tokio::time::sleep(Duration::from_millis(450)).await;
        let Ok(next) = file.file(&pool).await else {
            continue;
        };
        if stamp.as_ref() == Some(&next) {
            continue;
        }
        tokio::time::sleep(Duration::from_millis(350)).await;
        if file.file(&pool).await.ok().as_ref() != Some(&next) {
            continue;
        }
        if let Ok(digest) = file.digest(&pool).await {
            stamp = Some(next);
            if digest != last {
                last = digest;
                notify(digest);
            }
        }
    }
}
