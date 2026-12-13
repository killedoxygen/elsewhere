//! Serialize snapshots off the UI thread. A newer pending snapshot supersedes older ones.
use anyhow::{Context, Result};
use serde::{Serialize, de::DeserializeOwned};
use std::{path::PathBuf, sync::mpsc, thread};

fn path(name: &str) -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("elsewhere").join(name))
}

pub fn load<T: Default + DeserializeOwned>(name: &str) -> T {
    path(name)
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn write<T: Serialize>(name: &str, value: &T) -> Result<()> {
    let path = path(name).context("No app settings directory")?;
    let dir = path.parent().unwrap();
    std::fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut file, value)?;
    file.persist(path)?;
    Ok(())
}

pub struct Writer<T> {
    sender: Option<mpsc::Sender<T>>,
    worker: Option<thread::JoinHandle<()>>,
}
impl<T: Serialize + Send + 'static> Writer<T> {
    pub fn new(name: &'static str, report: impl Fn(String) + Send + 'static) -> Self {
        let (sender, inbox) = mpsc::channel();
        let worker = thread::spawn(move || {
            while let Ok(first) = inbox.recv() {
                let next = inbox.try_iter().last().unwrap_or(first);
                if let Err(e) = write(name, &next) {
                    report(format!("Couldn’t save {name}. {e}"));
                }
            }
        });
        Self {
            sender: Some(sender),
            worker: Some(worker),
        }
    }
    pub fn save(&self, snapshot: T) {
        let _ = self.sender.as_ref().unwrap().send(snapshot);
    }
}
impl<T> Drop for Writer<T> {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
