//! All windows share the same files. Hold the transaction lock only while
//! reading and publishing snapshots. The last window releases the live lock.
use anyhow::{Context, Result};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs::{self, File},
    io::{BufWriter, ErrorKind, Write},
    path::Path,
    sync::{Arc, Mutex, mpsc},
    thread,
};

pub fn lock(dir: &Path) -> Result<File> {
    fs::create_dir_all(dir)?;
    let guard = File::options()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(dir.join("state.lock"))?;
    guard.lock()?;
    Ok(guard)
}

/// Call under the transaction lock. Only the first window can take over
/// pending jobs from an earlier run. A crash releases both OS locks.
pub fn join(dir: &Path) -> Result<(File, bool)> {
    let lease = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("windows.lock"))?;
    let first = match lease.try_lock() {
        Ok(()) => {
            lease.unlock()?;
            true
        }
        Err(fs::TryLockError::WouldBlock) => false,
        Err(fs::TryLockError::Error(err)) => return Err(err.into()),
    };
    lease.lock_shared()?;
    Ok((lease, first))
}

pub fn read<T: Default + DeserializeOwned>(path: &Path) -> Result<T> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .with_context(|| format!("Cannot read {}", path.display())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e.into()),
    }
}

pub fn write<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let dir = path.parent().context("No app settings directory")?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    {
        let mut output = BufWriter::with_capacity(64 * 1024, &mut file);
        serde_json::to_writer(&mut output, value)?;
        output.flush()?;
    }
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

/// One snapshot in progress and one pending. Even a slow disk cannot build
/// an unbounded queue of cloned transfer histories.
pub struct Writer<T> {
    pending: Arc<Mutex<T>>,
    sender: Option<mpsc::SyncSender<()>>,
    worker: Option<thread::JoinHandle<()>>,
}

impl<T: Default + Send + 'static> Writer<T> {
    pub fn new(mut write: impl FnMut(T) + Send + 'static) -> Self {
        let (sender, inbox) = mpsc::sync_channel(1);
        let pending = Arc::new(Mutex::new(T::default()));
        let mailbox = pending.clone();
        let worker = thread::spawn(move || {
            while inbox.recv().is_ok() {
                let snapshot = std::mem::take(&mut *mailbox.lock().unwrap());
                write(snapshot);
            }
        });
        Self {
            sender: Some(sender),
            worker: Some(worker),
            pending,
        }
    }
    pub fn save(&self, update: impl FnOnce(&mut T)) {
        let mut pending = self.pending.lock().unwrap();
        update(&mut pending);
        let _ = self.sender.as_ref().unwrap().try_send(());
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
#[cfg(test)]
mod tests {
    use crate::{
        app::Job,
        files::Kind,
        transfer::{Node, Transfer},
    };
    use std::{fs, time::Instant};
    #[test]
    #[ignore = "performance measurement"]
    fn history_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("transfers.json");
        let jobs = (0..5000)
            .map(|i| {
                Job::new(Transfer::new(
                    Node::Local(format!("Projects/site/{i}.jpg").into()),
                    Node::Remote("studio".into(), format!("/var/www/site/{i}.jpg")),
                    Kind::File,
                ))
            })
            .collect::<Vec<_>>();
        let mut samples = [0.; 5];
        for t in &mut samples {
            let start = Instant::now();
            super::write(&path, &jobs).unwrap();
            *t = start.elapsed().as_secs_f64() * 1000.;
            let saved: Vec<Job> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert!(
                saved
                    .iter()
                    .map(|j| j.task.id)
                    .eq(jobs.iter().map(|j| j.task.id))
            );
        }
        samples.sort_by(f64::total_cmp);
        println!("5k jobs save median {:.3} ms", samples[2]);
    }
}
