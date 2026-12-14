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

enum Provider {
    Ftp(ftp::Ftp),
    Dav(dav::Dav),
    S3(s3::Bucket),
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
        hidden: name.starts_with('.'),
        name,
        kind,
        size,
        modified,
        target: None,
        details: Default::default(),
        permissions: None,
    })
}

pub(super) fn stamp(e: Entry) -> Stamp {
    Stamp {
        kind: e.kind,
        size: e.size,
        modified: e.modified,
        mode: None,
    }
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
        match &self.provider {
            Provider::Ftp(f) => f.list(&path).await,
            Provider::Dav(d) => d.list(&path).await,
            Provider::S3(s) => s.list(&path).await,
        }
    }
    pub async fn stat(&self, path: &str) -> Result<Option<Stamp>> {
        let path = canonical(path)?;
        if path == "/" {
            return Ok(Some(Stamp {
                kind: Kind::Folder,
                size: 0,
                modified: None,
                mode: None,
            }));
        }
        match &self.provider {
            Provider::Ftp(f) => f.stat(&path).await,
            Provider::Dav(d) => d.stat(&path).await,
            Provider::S3(s) => s.stat(&path).await,
        }
    }
    pub async fn reader(&self, path: &str) -> Result<Reader> {
        let path = canonical(path)?;
        match &self.provider {
            Provider::Ftp(f) => f.reader(&path).await,
            Provider::Dav(d) => d.reader(&path).await,
            Provider::S3(s) => s.reader(&path).await,
        }
    }
    pub async fn mkdir(&self, path: &str) -> Result<()> {
        let path = canonical(path)?;
        ensure!(
            self.stat(&path).await?.is_none(),
            "Destination already exists"
        );
        match &self.provider {
            Provider::Ftp(f) => f.mkdir(&path).await,
            Provider::Dav(d) => d.mkdir(&path).await,
            Provider::S3(s) => s.mkdir(&path).await,
        }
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
        match &self.provider {
            Provider::Ftp(f) => f.remove(&path, folder).await,
            Provider::Dav(d) => d.remove(&path, folder).await,
            Provider::S3(s) => s.remove(&path, folder).await,
        }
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
