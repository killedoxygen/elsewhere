//! A journal belongs to one random staging key and one account. Keep confirmed
//! part revisions, never the source path, URL, credentials or file contents.
use super::{parts::Parts, *};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{path::PathBuf, sync::atomic::Ordering::Relaxed};
use tokio::io::AsyncReadExt;

const MIB: u64 = 1024 * 1024;
const PARTS: u64 = 10_000;

#[derive(Clone, Serialize, Deserialize)]
struct Part {
    hash: [u8; 32],
    tag: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct Journal {
    upload: String,
    size: u64,
    confirmed: Vec<Part>,
}

impl Journal {
    async fn save(&self, file: PathBuf) -> Result<()> {
        let snapshot = self.clone();
        tokio::task::spawn_blocking(move || crate::store::write(&file, &snapshot))
            .await?
            .context("Cannot save the S3 recovery record. Check space in your settings folder.")
    }
}

impl Parts {
    pub fn enabled(size: u64, progress: &Progress) -> bool {
        size > 8 * MIB
            && size <= 64 * MIB * PARTS
            && progress.checkpoints.load(Relaxed)
            && progress.source.get().is_some_and(|s| s.kind == Kind::File)
    }

    fn file(&self, path: &str) -> Result<PathBuf> {
        let dir = self
            .recovery_dir
            .as_ref()
            .context("No folder for S3 recovery")?;
        Ok(dir.join(format!("{}.json", self.key(path))))
    }

    /// The caller has read the complete staging object back and matched it
    /// against the source. Completion consumed the upload ID even when its
    /// reply never reached us. No abort or new upload is needed.
    pub async fn forget(&self, path: &str) -> Result<()> {
        match tokio::fs::remove_file(self.file(path)?).await {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    pub async fn discard(&self, path: &str) -> Result<()> {
        let file = self.file(path)?;
        let bytes = match tokio::fs::read(&file).await {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let state: Journal = serde_json::from_slice(&bytes)?;
        self.discard_upload(path, &state.upload).await
    }

    async fn discard_upload(&self, path: &str, upload: &str) -> Result<()> {
        if let Err(e) = self.abort(path, upload).await
            && !e.is::<RestartRequired>()
        {
            return Err(e);
        }
        self.forget(path).await
    }

    pub async fn upload(
        &self,
        path: &str,
        input: &mut Reader,
        size: u64,
        progress: &Progress,
    ) -> Result<u64> {
        let file = self.file(path)?;
        let mut state = match tokio::fs::read(&file).await {
            Ok(data) => serde_json::from_slice::<Journal>(&data)
                .context("Cannot read the saved S3 upload")?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                tokio::fs::create_dir_all(file.parent().unwrap()).await?;
                let state = Journal {
                    upload: self.begin(path).await?,
                    size,
                    confirmed: Vec::new(),
                };
                if let Err(e) = state.save(file.clone()).await {
                    let _ = self.abort(path, &state.upload).await;
                    return Err(e);
                }
                state
            }
            Err(e) => return Err(e.into()),
        };
        let result = self
            .send_parts(path, input, size, progress, &mut state)
            .await;
        match &result {
            Ok(_) => self.forget(path).await?,
            Err(error) if error.is::<RestartRequired>() || progress.cancel.load(Relaxed) => {
                if let Err(cleanup) = self.discard_upload(path, &state.upload).await {
                    return result.with_context(|| {
                        format!("Could not discard the saved S3 upload. {cleanup:#}")
                    });
                }
            }
            Err(_) => {}
        }
        result
    }

    async fn send_parts(
        &self,
        path: &str,
        input: &mut Reader,
        size: u64,
        progress: &Progress,
        state: &mut Journal,
    ) -> Result<u64> {
        let chunk = size.div_ceil(PARTS).next_multiple_of(MIB).max(8 * MIB);
        let count = size.div_ceil(chunk) as usize;
        ensure!(
            state.size == size && state.confirmed.len() <= count,
            RestartRequired("The upload size changed. Start over.")
        );
        for i in 0..count {
            progress.check()?;
            let n = (size - i as u64 * chunk).min(chunk);
            let mut data = vec![0; n as usize];
            for block in data.chunks_mut(128 * 1024) {
                progress.check()?;
                input.read_exact(block).await?;
            }
            let hash = Sha256::digest(&data).into();
            if let Some(saved) = state.confirmed.get(i) {
                ensure!(
                    saved.hash == hash,
                    RestartRequired("The file no longer matches the saved S3 parts. Start over.")
                );
                progress.reused.fetch_add(n, Relaxed);
            } else {
                progress.before_write(n).await?;
                let tag = self.put(path, &state.upload, i + 1, data).await?;
                state.confirmed.push(Part { tag, hash });
                state.save(self.file(path)?).await?;
            }
            progress.bytes.fetch_add(n, Relaxed);
        }
        ensure!(
            input.read(&mut [0]).await? == 0,
            RestartRequired("The file grew while uploading. Start over.")
        );
        progress.check()?;
        self.complete(
            path,
            &state.upload,
            state.confirmed.iter().map(|p| p.tag.as_str()),
        )
        .await?;
        Ok(size)
    }
}

#[tokio::test]
async fn failed_abort_keeps_the_original_upload_id() -> Result<()> {
    // Reserve a loopback port without listening, so abort cannot succeed.
    let socket = tokio::net::TcpSocket::new_v4()?;
    socket.bind("127.0.0.1:0".parse()?)?;
    let address = Address::parse(&format!("s3+http://test@{}/bucket", socket.local_addr()?))?;
    let mut parts = Parts::new(&address, "fixture")?;
    let root = tempfile::tempdir()?;
    parts.recovery_dir = Some(root.path().to_owned());
    let file = parts.file("/stage")?;
    let record = r#"{"upload":"original","size":3,"confirmed":[]}"#;
    std::fs::write(&file, record)?;
    let mut input: Reader = Box::new(tokio::io::empty());
    let error = parts
        .upload("/stage", &mut input, 0, &Progress::default())
        .await
        .unwrap_err();
    assert!(error.is::<RestartRequired>() && error.to_string().contains("Could not discard"));
    assert_eq!(std::fs::read_to_string(file)?, record);
    Ok(())
}
