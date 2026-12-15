//! One update at a time. Workers may only prepare a replacement. The window
//! authorizes installation once the normal close checks have passed.
mod changelog;
mod install;
mod release;
mod setup;
pub use changelog::Entry;
pub use setup::Setup;

use super::{Event, Model};
use anyhow::Result;
use install::{Prepared, Target};
use release::Package;
pub use release::RELEASES;
use semver::Version;
use std::{path::PathBuf, time::Duration};
use tokio::task::{self, JoinHandle};

pub use install::restart;

#[derive(Default)]
pub enum Update {
    #[default]
    Idle,
    Checking,
    Current,
    Available(Package),
    Downloading(Version),
    Ready(Version, Prepared),
    Failed(String),
}

impl Update {
    // Redirects to release storage may include signed URLs. Keep those out of
    // the UI, including when a download times out partway through.
    fn failed(action: &str, error: anyhow::Error) -> Self {
        let detail = match error.downcast_ref::<reqwest::Error>() {
            Some(e) if e.is_timeout() => "The request timed out.".into(),
            Some(e) => match e.status() {
                Some(status) => format!("GitHub returned {status}."),
                None => "Check your internet connection and try again.".into(),
            },
            None => error.to_string(),
        };
        Self::Failed(format!("Couldn’t {action}. {detail}"))
    }
}

pub struct Updates {
    pub state: Update,
    changelog: Vec<Entry>,
    target: Target,
    task: Option<JoinHandle<()>>,
    pub restart: bool,
}

impl Updates {
    pub(super) fn new() -> Self {
        Self {
            state: Update::Idle,
            changelog: changelog::history(&changelog::INSTALLED, Vec::new()),
            target: Target::detect(),
            task: None,
            restart: false,
        }
    }

    pub fn supported(&self) -> bool {
        matches!(self.target, Target::InPlace(_))
    }

    pub fn needs_install(&self) -> bool {
        self.setup().is_some()
    }

    pub fn ready(&self) -> bool {
        matches!(self.state, Update::Ready(..))
    }

    fn cancel(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
            self.state = Update::Idle;
        }
    }

    pub fn install_on_close(&mut self, automatic: bool) -> Result<Option<PathBuf>> {
        if !self.restart && (!automatic || !self.ready()) {
            return Ok(None);
        }
        let Update::Ready(_, prepared) = std::mem::take(&mut self.state) else {
            anyhow::bail!("The update is no longer ready");
        };
        let Target::InPlace(target) = &self.target else {
            anyhow::bail!("Update this installation manually");
        };
        let exe = target.install(prepared)?;
        Ok(std::mem::take(&mut self.restart).then_some(exe))
    }
}

impl Model {
    pub(super) fn start_updates(&mut self) {
        if !self.updates.supported() {
            return;
        }
        self.auto_check();
        let send = self.send.clone();
        self.runtime.spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(6 * 60 * 60)).await;
                send.send(Event::CheckUpdates);
            }
        });
    }

    pub(super) fn auto_check(&mut self) {
        if self.preferences.auto_update && self.updates.supported() {
            self.check_updates();
        }
    }

    pub fn toggle_updates(&mut self) {
        self.preferences.auto_update = !self.preferences.auto_update;
        self.preferences.save();
        if self.preferences.auto_update {
            self.auto_check();
        } else {
            self.updates.cancel();
        }
    }

    pub fn check_updates(&mut self) {
        if self.quitting || self.updates.task.is_some() || self.updates.ready() {
            return;
        }
        self.updates.state = Update::Checking;
        let send = self.send.clone();
        self.updates.task = Some(self.runtime.spawn(async move {
            let (state, notes) = match release::check().await {
                Ok((package, notes)) => (
                    package.map_or(Update::Current, Update::Available),
                    Some(notes),
                ),
                Err(err) => (Update::failed("check for updates", err), None),
            };
            send.send(Event::Update(task::id(), state, notes));
        }));
    }

    pub fn download_update(&mut self) {
        let (Target::InPlace(target), Update::Available(package)) =
            (&self.updates.target, &self.updates.state)
        else {
            return;
        };
        if self.quitting {
            return;
        }
        let package = package.clone();
        self.updates.state = Update::Downloading(package.version.clone());
        let stage = target.stage();
        let send = self.send.clone();
        self.updates.task = Some(self.runtime.spawn(async move {
            let prepare = async {
                let stage = stage?;
                package.download(&stage.path().join("download")).await?;
                task::spawn_blocking(move || Prepared::new(stage, package.digest)).await?
            };
            let state = match prepare.await {
                Ok(payload) => Update::Ready(package.version, payload),
                Err(err) => Update::failed("prepare the update", err),
            };
            send.send(Event::Update(task::id(), state, None));
        }));
    }

    pub(super) fn update_result(&mut self, id: task::Id, state: Update, notes: Option<Vec<Entry>>) {
        // A cancelled worker may already have put its result in the queue.
        if self.updates.task.as_ref().map(JoinHandle::id) != Some(id) {
            return;
        }
        self.updates.task = None;
        if let Some(notes) = notes {
            self.updates.changelog = notes;
        }
        self.updates.state = state;
        if matches!(self.updates.state, Update::Available(_)) && self.preferences.auto_update {
            self.download_update();
        }
    }
}
