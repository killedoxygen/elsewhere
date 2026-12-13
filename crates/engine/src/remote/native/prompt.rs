//! One reply per challenge. No passwords in the app model, preferences or logs.
use anyhow::{Result, bail};
use std::{path::PathBuf, sync::Arc};
use tokio::sync::oneshot;
use zeroize::Zeroizing;

pub type Prompt = Arc<dyn Fn(Challenge) + Send + Sync>;

pub struct Challenge {
    pub id: u64,
    pub endpoint: String,
    pub question: Question,
    pub respond: oneshot::Sender<Answer>,
}

pub enum Question {
    Insecure,
    Account {
        access_key: bool,
        cleartext: bool,
    },
    Verify {
        algorithm: String,
        fingerprint: String,
    },
    Login {
        password: bool,
        key: bool,
        interactive: bool,
        second_factor: bool,
    },
    Passphrase(String),
    Identity(Vec<String>),
    Interactive {
        instruction: String,
        label: String,
    },
}

impl Question {
    pub fn needs_text(&self) -> bool {
        matches!(
            self,
            Self::Account { .. }
                | Self::Passphrase(_)
                | Self::Interactive { .. }
                | Self::Login { password: true, .. }
        )
    }
}

pub enum Answer {
    Trust,
    Secret(Zeroizing<String>),
    Remember(Zeroizing<String>),
    Saved,
    AllowInsecure,
    Key(PathBuf),
    Agent,
    Identity(usize),
    Interactive,
}

#[derive(Clone)]
pub(in crate::remote) struct Prompter {
    pub endpoint: String,
    pub send: Prompt,
}

impl Prompter {
    pub async fn ask(&self, question: Question) -> Result<Answer> {
        let (respond, reply) = oneshot::channel();
        (self.send)(Challenge {
            id: fastrand::u64(..),
            endpoint: self.endpoint.clone(),
            question,
            respond,
        });
        Ok(reply
            .await
            .map_err(|_| LoginStopped("Connection canceled.".into()))?)
    }

    pub async fn secret(&self, question: Question) -> Result<Zeroizing<String>> {
        let Answer::Secret(value) = self.ask(question).await? else {
            bail!("Expected a text response");
        };
        Ok(value)
    }
}

/// A user decision or identity mismatch must never trigger automatic retries.
#[derive(Debug)]
pub struct LoginStopped(pub String);

impl std::fmt::Display for LoginStopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for LoginStopped {}
