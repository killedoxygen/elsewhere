use super::*;
use opendal::{ErrorKind, Metadata, Operator, services::S3};
use tokio_util::compat::FuturesAsyncReadCompatExt;

mod multipart;
mod parts;
pub(super) struct Bucket(Operator, Box<parts::Parts>);
fn folder(path: &str) -> String {
    format!("{}/", path.trim_end_matches('/'))
}
fn metadata(m: &Metadata) -> Stamp {
    Stamp {
        kind: if m.is_dir() { Kind::Folder } else { Kind::File },
        size: m.content_length(),
        modified: m.last_modified().map(Into::into),
        mode: None,
    }
}
impl Bucket {
    pub fn new(a: &Address, secret: &str) -> Result<Self> {
        ensure!(!secret.is_empty(), "Enter the S3 secret access key.");
        opendal::install_default();
        let builder = S3::default()
            .bucket(&a.bucket)
            .endpoint(&a.endpoint)
            .region(&a.region)
            .disable_config_load()
            .disable_ec2_metadata()
            .access_key_id(&a.user)
            .secret_access_key(secret);
        Ok(Self(
            Operator::new(builder)?,
            Box::new(parts::Parts::new(a, secret)?),
        ))
    }
    pub async fn list(&self, path: &str) -> Result<Vec<Entry>> {
        let prefix = folder(path);
        let mut entries = Vec::new();
        let mut names = std::collections::HashSet::new();
        for row in self.0.list(&prefix).await? {
            if row.path() == prefix.trim_start_matches('/') {
                continue;
            }
            let name = row.name().trim_end_matches('/');
            ensure!(
                names.insert(name.to_owned()),
                "S3 has both a prefix and an object named {name}. Use distinct names."
            );
            let m = metadata(row.metadata());
            entries.push(item(name.to_string(), m.kind, m.size, m.modified)?);
        }
        Ok(entries)
    }
    pub async fn stat(&self, path: &str) -> Result<Option<Stamp>> {
        match self.0.stat(path).await {
            Ok(m) => return Ok(Some(metadata(&m))),
            Err(e) if e.kind() == ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        // A prefix can exist without a directory marker. Probe one child
        // instead of listing every sibling of each new staging key.
        use futures_util::TryStreamExt;
        let mut children = self.0.lister_with(&folder(path)).limit(1).await?;
        Ok(children.try_next().await?.map(|_| VIRTUAL_FOLDER))
    }
    pub async fn reader(&self, path: &str) -> Result<Reader> {
        let r = self
            .0
            .reader(path)
            .await?
            .into_futures_async_read(..)
            .await?;
        Ok(Box::new(r.compat()))
    }
    pub async fn range(&self, path: &str, headers: http::HeaderMap) -> Result<reqwest::Response> {
        self.1
            .send(http::Method::GET, path, &[], Vec::new(), headers)
            .await
    }
    pub async fn fill(
        &self,
        path: &str,
        input: &mut Reader,
        size: u64,
        progress: &Progress,
    ) -> Result<u64> {
        if parts::Parts::enabled(size, progress) {
            return self.1.upload(path, input, size, progress).await;
        }
        let mut writer = self
            .0
            .writer_with(path)
            .if_not_exists(true)
            .chunk(8 * 1024 * 1024)
            .await?;
        let mut buf = vec![0; progress.buffer_size(128 * 1024)];
        let mut n = 0;
        let result = async {
            use tokio::io::AsyncReadExt;
            loop {
                progress.check()?;
                let count = input.read(&mut buf).await?;
                if count == 0 {
                    break;
                }
                progress.before_write(count as u64).await?;
                writer.write(buf[..count].to_vec()).await?;
                n += count as u64;
                progress
                    .bytes
                    .fetch_add(count as u64, std::sync::atomic::Ordering::Relaxed);
            }
            writer.close().await?;
            Ok::<_, anyhow::Error>(n)
        }
        .await;
        if result.is_err() {
            let _ = writer.abort().await;
        }
        result
    }
    pub async fn staged(&self, path: &str) -> Result<()> {
        self.1.forget(path).await
    }

    pub async fn discard_upload(&self, path: &str) -> Result<()> {
        self.1.discard(path).await
    }
    pub async fn mkdir(&self, path: &str) -> Result<()> {
        self.0.create_dir(&folder(path)).await?;
        Ok(())
    }
    pub async fn remove(&self, path: &str, is_dir: bool) -> Result<()> {
        if is_dir {
            self.0.delete(&folder(path)).await?
        } else {
            self.0.delete(path).await?
        }
        Ok(())
    }
    pub async fn revision(&self, path: &str) -> Result<String> {
        Ok(self
            .0
            .stat(path)
            .await?
            .etag()
            .context("Missing destination revision")?
            .to_owned())
    }
    pub async fn rename(&self, from: &str, to: &str, target: &Revision) -> Result<()> {
        let source = self
            .0
            .stat(from)
            .await
            .context("S3 can move individual objects only")?;
        let etag = source.etag().context("Missing object revision")?.to_owned();
        let copy = self.0.copy_with(from, to);
        match target {
            Revision::Entity(tag) => copy.if_match(tag).await?,
            Revision::Missing => copy.if_not_exists(true).await?,
            _ => bail!("Cannot replace an S3 object without a revision"),
        };
        let written = self.0.stat(to).await?;
        ensure!(
            written.content_length() == source.content_length(),
            "S3 copy size mismatch. Source kept."
        );
        self.0
            .delete_with(from)
            .if_match(&etag)
            .await
            .context("S3 copied the object but could not remove the original")?;
        Ok(())
    }
}
