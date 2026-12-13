//! The built-in transport owns a private pin per host and port. Never alter
//! the user's SSH configuration or silently replace a previously seen key.
use super::{Answer, LoginStopped, Question, prompt::Prompter};
use anyhow::{Context, Result, ensure};
use russh::keys::{HashAlg, PublicKey};
use sha2::{Digest, Sha256};
use std::{io::Write, path::PathBuf};

#[derive(Clone)]
pub(super) struct Trust {
    directory: PathBuf,
    known_hosts: Option<PathBuf>,
    host: String,
    port: u16,
}

impl Trust {
    pub fn new(host: &str, port: u16) -> Result<Self> {
        Ok(Self {
            directory: dirs::config_dir()
                .context("No configuration folder available")?
                .join("elsewhere")
                .join("host-keys"),
            known_hosts: dirs::home_dir().map(|home| home.join(".ssh/known_hosts")),
            host: host.to_ascii_lowercase(),
            port,
        })
    }

    #[cfg(test)]
    pub(super) fn fixture(directory: &std::path::Path) -> Self {
        Self {
            directory: directory.to_owned(),
            known_hosts: Some(directory.join("known_hosts")),
            host: "fixture.invalid".into(),
            port: 22,
        }
    }

    fn path(&self) -> PathBuf {
        let address = format!("[{}]:{}", self.host, self.port);
        self.directory
            .join(format!("{:x}", Sha256::digest(address.as_bytes())))
    }

    fn changed(&self, fingerprint: &str) -> LoginStopped {
        LoginStopped(format!(
            "Host key verification failed for {} on port {}. The server presented {fingerprint}. Verify this change with the server administrator before connecting.",
            self.host, self.port
        ))
    }

    fn check(&self, fingerprint: &str) -> Result<bool> {
        match std::fs::read_to_string(self.path()) {
            Ok(saved) if saved.trim() == fingerprint => Ok(true),
            Ok(_) => Err(self.changed(fingerprint).into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e).context("Could not read the saved server identity"),
        }
    }

    fn save(&self, fingerprint: &str) -> Result<()> {
        std::fs::create_dir_all(&self.directory)?;
        let mut file = tempfile::NamedTempFile::new_in(&self.directory)?;
        writeln!(file, "{fingerprint}")?;
        file.as_file().sync_all()?;
        match file.persist_noclobber(self.path()) {
            Ok(_) => Ok(()),
            Err(e)
                if e.error.kind() == std::io::ErrorKind::AlreadyExists
                    && self.check(fingerprint)? =>
            {
                Ok(())
            }
            Err(e) => Err(e.error).context("Could not remember the server identity"),
        }
    }

    pub async fn verify(&self, key: &PublicKey, ui: &Prompter) -> Result<String> {
        let fingerprint = key.fingerprint(HashAlg::Sha256).to_string();
        let db = self.clone();
        let presented = fingerprint.clone();
        let trusted = tokio::task::spawn_blocking(move || -> Result<bool> {
            let pinned = db.check(&presented)?;
            // Consult the file even for an existing pin so revocations win.
            if let Some(path) = &db.known_hosts
                && let Some(matches) = super::known::check(path, &db.host, db.port, &presented)?
            {
                ensure!(matches, db.changed(&presented));
                if !pinned {
                    db.save(&presented)?;
                }
                return Ok(true);
            }
            Ok(pinned)
        })
        .await??;
        if !trusted {
            let answer = ui
                .ask(Question::Verify {
                    algorithm: key.algorithm().to_string(),
                    fingerprint: fingerprint.clone(),
                })
                .await?;
            ensure!(
                matches!(answer, Answer::Trust),
                "Server identity was not accepted"
            );
            let db = self.clone();
            let accepted = fingerprint.clone();
            tokio::task::spawn_blocking(move || db.save(&accepted)).await??;
        }
        Ok(fingerprint)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pins_are_per_port_and_a_second_writer_cannot_replace_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Trust {
            directory: dir.path().to_owned(),
            known_hosts: None,
            host: "::1".into(),
            port: 22,
        };
        db.save("first").unwrap();
        db.save("first").unwrap();
        assert!(db.save("second").is_err());
        assert!(db.check("first").unwrap());
        assert!(db.check("second").is_err());
        db.port = 2222;
        assert!(!db.check("second").unwrap());
    }
}
