//! Storage operations keep each protocol's path and publication semantics.
//! All providers share the same transfer jobs, guards and progress reporting.
use crate::transfer::publication::Revision;
use explorer::{Entry, Kind};
mod dav;
mod ftp;
mod s3;
use super::{
    native::{Answer, LoginStopped, Prompt, Prompter, Question},
    vault::{Credential, Pending},
};
use crate::{
    address::service::{Address, Protocol},
    transfer::{Progress, Reader, RestartRequired, Stamp},
};
use anyhow::{Context, Result, bail, ensure};

pub struct Storage {
    provider: Provider,
    pub home: String,
    pub protocol: Protocol,
}

/// A storage root or implicit prefix without its own metadata.
const VIRTUAL_FOLDER: Stamp = Stamp {
    kind: Kind::Folder,
    size: 0,
    modified: None,
    mode: None,
};

enum Provider {
    Ftp(ftp::Ftp),
    Dav(dav::Dav),
    S3(s3::Bucket),
}

// Only forward operations with identical signatures. Publication and
// resuming uploads have different requirements for each protocol.
macro_rules! dispatch {
    ($provider:expr, $method:ident($($arg:expr),+)) => {
        match &$provider {
            Provider::Ftp(p) => p.$method($($arg),+).await,
            Provider::Dav(p) => p.$method($($arg),+).await,
            Provider::S3(p) => p.$method($($arg),+).await,
        }
    };
}

pub(crate) enum RangeRead {
    Block(Reader),
    Full(Reader),
    Unsupported,
}

fn strong_etag(headers: &http::HeaderMap) -> Option<&str> {
    let mut tags = headers.get_all(http::header::ETAG).iter();
    let tag = tags.next()?.to_str().ok()?;
    if tags.next().is_some() {
        return None;
    }
    let value = tag.strip_prefix('"')?.strip_suffix('"')?;
    (!value.contains(['"', ' ', '\t'])).then_some(tag)
}

fn range_response(
    response: reqwest::Response,
    span: &str,
    size: u64,
    revision: &mut Option<String>,
) -> Result<RangeRead> {
    use futures_util::TryStreamExt;
    use http::{StatusCode, header};
    use tokio_util::io::StreamReader;
    let reader = |res: reqwest::Response| -> Reader {
        Box::new(StreamReader::new(
            res.bytes_stream().map_err(std::io::Error::other),
        ))
    };

    // Some servers ignore Range. Reuse that response only before any
    // ranges have been cached, avoiding a second GET for a large file.
    if revision.is_none() && response.status() == StatusCode::OK {
        return Ok(RangeRead::Full(reader(response)));
    }
    let tag = strong_etag(response.headers());
    if let Some(expected) = revision.as_deref() {
        ensure!(
            tag == Some(expected),
            "The PDF changed. Reopen the preview."
        );
    }
    ensure!(
        response.status() == StatusCode::PARTIAL_CONTENT
            && response
                .headers()
                .get(header::CONTENT_RANGE)
                .is_some_and(|h| *h == format!("bytes {span}/{size}")),
        "The server returned an unexpected file range."
    );
    let Some(tag) = tag else {
        return Ok(RangeRead::Unsupported);
    };
    revision.get_or_insert_with(|| tag.to_owned());
    Ok(RangeRead::Block(reader(response)))
}

pub fn canonical(path: &str) -> Result<String> {
    ensure!(
        !path.chars().any(char::is_control),
        "Unsupported character in path"
    );
    let mut parts = Vec::new();
    for piece in path.split('/') {
        match piece {
            "" | "." => (),
            ".." => {
                parts.pop();
            }
            _ => parts.push(piece),
        }
    }
    Ok(format!("/{}", parts.join("/")))
}

pub(super) fn item(
    name: String,
    kind: Kind,
    size: u64,
    modified: Option<std::time::SystemTime>,
) -> Result<Entry> {
    ensure!(
        !matches!(name.as_str(), "" | "." | "..")
            && !name.contains('/')
            && !name.chars().any(char::is_control),
        "Invalid server entry"
    );
    Ok(Entry {
        size,
        modified,
        ..Entry::new(name, kind)
    })
}

impl Storage {
    pub async fn connect(a: &Address, send: Prompt) -> Result<(Self, Option<Pending>)> {
        let ui = Prompter {
            endpoint: a.session.clone(),
            send,
        };
        if a.cleartext {
            ensure!(
                matches!(ui.ask(Question::Insecure).await?, Answer::AllowInsecure),
                LoginStopped("Cleartext connection canceled.".into())
            );
        }
        let credential = if !a.user.is_empty() {
            let answer = ui
                .ask(Question::Account {
                    access_key: a.protocol == Protocol::S3,
                    cleartext: a.cleartext,
                })
                .await?;
            ensure!(
                !a.cleartext || matches!(answer, Answer::Secret(_)),
                "Keychain credentials cannot be used over cleartext."
            );
            Some(Credential::resolve(answer, &a.session).await?)
        } else {
            None
        };
        let secret = credential
            .as_ref()
            .map(|c| c.value.as_str())
            .unwrap_or_default();
        let mut home = "/".to_owned();
        let provider = match a.protocol {
            Protocol::Ftp | Protocol::Ftps => {
                let (client, path) = ftp::Ftp::connect(a, secret).await?;
                home = canonical(&path)?;
                Provider::Ftp(client)
            }
            Protocol::WebDav => Provider::Dav(dav::Dav::new(a, secret)?),
            Protocol::S3 => Provider::S3(s3::Bucket::new(a, secret)?),
        };
        Ok((
            Self {
                provider,
                home,
                protocol: a.protocol,
            },
            credential.and_then(|c| c.pending()),
        ))
    }
    pub async fn list(&self, path: &str) -> Result<Vec<Entry>> {
        let path = canonical(path)?;
        dispatch!(self.provider, list(&path))
    }
    pub async fn stat(&self, path: &str) -> Result<Option<Stamp>> {
        let path = canonical(path)?;
        if path == "/" {
            return Ok(Some(VIRTUAL_FOLDER));
        }
        dispatch!(self.provider, stat(&path))
    }
    pub async fn reader(&self, path: &str) -> Result<Reader> {
        let path = canonical(path)?;
        dispatch!(self.provider, reader(&path))
    }
    /// Keep a strong ETag for the lifetime of the block cache. Only the
    /// first request may fall back to a single sequential download.
    pub(crate) async fn range(
        &self,
        path: &str,
        bytes: std::ops::Range<u64>,
        size: u64,
        revision: &mut Option<String>,
    ) -> Result<RangeRead> {
        use http::{HeaderMap, header};
        let path = canonical(path)?;
        ensure!(
            bytes.start < bytes.end && bytes.end <= size,
            "Invalid file range."
        );
        let span = format!("{}-{}", bytes.start, bytes.end - 1);
        let mut headers = HeaderMap::new();
        headers.insert(header::RANGE, format!("bytes={span}").parse()?);
        if let Some(tag) = revision.as_ref() {
            headers.insert(header::IF_MATCH, tag.parse()?);
        }
        let response = match &self.provider {
            Provider::Ftp(_) => return Ok(RangeRead::Unsupported),
            Provider::Dav(dav) => dav.range(&path, headers).await?,
            Provider::S3(bucket) => bucket.range(&path, headers).await?,
        };
        range_response(response, &span, size, revision)
    }
    pub async fn mkdir(&self, path: &str) -> Result<()> {
        let path = canonical(path)?;
        ensure!(
            self.stat(&path).await?.is_none(),
            "Destination already exists"
        );
        dispatch!(self.provider, mkdir(&path))
    }
    /// Make an empty file. It fails if something of that name is already there.
    pub async fn create(&self, path: &str) -> Result<()> {
        let mut nothing: Reader = Box::new(tokio::io::empty());
        let mut owned = false;
        self.fill(
            path,
            &mut nothing,
            None,
            0,
            &Progress::default(),
            &mut owned,
        )
        .await
        .map(drop)
    }
    pub(crate) async fn discard_upload(&self, path: &str) -> Result<()> {
        if let Provider::S3(s) = &self.provider {
            s.discard_upload(&canonical(path)?).await?;
        }
        Ok(())
    }
    pub async fn remove(&self, path: &str, folder: bool) -> Result<()> {
        let path = canonical(path)?;
        ensure!(path != "/", "Cannot remove the server root");
        if folder {
            ensure!(
                self.list(&path).await?.is_empty(),
                "This folder is not empty"
            )
        }
        dispatch!(self.provider, remove(&path, folder))
    }
    pub(crate) async fn revision(&self, path: &str) -> Result<Revision> {
        let path = canonical(path)?;
        match &self.provider {
            Provider::Ftp(_) => Ok(Revision::Present),
            Provider::Dav(d) => d.revision(&path).await.map(Revision::Entity),
            Provider::S3(s) => s.revision(&path).await.map(Revision::Entity),
        }
    }

    /// A user rename must preserve the source on failure and never overwrite.
    pub(crate) async fn rename(&self, from: &str, to: &str) -> Result<()> {
        self.publish(from, to, &Revision::Missing, true).await
    }

    pub(crate) async fn publish(
        &self,
        from: &str,
        to: &str,
        target: &Revision,
        recoverable: bool,
    ) -> Result<()> {
        let replace = !matches!(target, Revision::Missing);
        let from = canonical(from)?;
        let to = canonical(to)?;
        ensure!(from != "/" && to != "/" && from != to, "Invalid rename");
        if !replace {
            ensure!(
                self.stat(&to).await?.is_none(),
                "Destination already exists"
            )
        }
        match &self.provider {
            Provider::Ftp(f) => f.rename(&from, &to, replace).await,
            Provider::Dav(d) => d.rename(&from, &to, target, recoverable).await,
            Provider::S3(s) => s.rename(&from, &to, target).await,
        }
    }
    pub async fn fill(
        &self,
        path: &str,
        input: &mut Reader,
        offset: Option<u64>,
        size: u64,
        progress: &Progress,
        owned: &mut bool,
    ) -> Result<u64> {
        let path = canonical(path)?;
        if offset.is_none() {
            ensure!(
                self.stat(&path).await?.is_none(),
                "Staging file already exists"
            )
        }
        let pos = offset.unwrap_or_default();
        // HTTP precondition failures leave someone else's object untouched.
        // FTP can leave our partial file as soon as the data stream opens.
        let result = match &self.provider {
            Provider::Ftp(f) => f.fill(&path, input, pos, progress, owned).await,
            Provider::Dav(d) if offset.is_none() => d.fill(&path, input, size, progress).await,
            Provider::S3(s) if offset.is_none() => s.fill(&path, input, size, progress).await,
            _ if offset.is_some()
                && progress
                    .source
                    .get()
                    .is_some_and(|s| s.kind == Kind::File && s.size == pos) =>
            {
                if let Provider::S3(s) = &self.provider {
                    s.staged(&path).await?;
                }
                Ok(pos)
            }
            _ => bail!(RestartRequired(
                "This provider requires a fresh upload. Choose Start over."
            )),
        };
        if result.is_ok() {
            *owned = true;
        }
        result
    }
}

#[cfg(test)]
mod tests;
