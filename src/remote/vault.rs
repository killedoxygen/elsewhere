//! An OS credential is scoped to the endpoint and account. For SSH, include
//! the verified server identity so a rotation cannot inherit a password.
use super::native::Answer;
use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;
type Secret = Zeroizing<String>;

pub struct Credential {
    pub value: Secret,
    save: Option<String>,
}

impl Credential {
    pub async fn resolve(answer: Answer, account: &str) -> Result<Self> {
        let id = format!("{:x}", Sha256::digest(account.as_bytes()));
        let mut save = None;
        let value = match answer {
            Answer::Secret(value) => value,
            Answer::Remember(value) => {
                save = Some(id);
                value
            }
            Answer::Saved => tokio::task::spawn_blocking(move || {
                keyring::Entry::new("Elsewhere", &id)?
                    .get_password()
                    .map(Zeroizing::new)
            })
            .await?
            .context("No password available in the system keychain. Enter it to sign in.")?,
            _ => bail!("Choose a password for this account."),
        };
        Ok(Self { value, save })
    }

    pub fn pending(&self) -> Option<Pending> {
        self.save.clone().map(|id| Pending(id, self.value.clone()))
    }
}

pub struct Pending(String, Secret);
impl Pending {
    pub async fn commit(self) -> Result<()> {
        tokio::task::spawn_blocking(move || {
            keyring::Entry::new("Elsewhere", &self.0)?.set_password(&self.1)
        })
        .await?
        .context("Unable to save the password in the system keychain. Check that it is unlocked.")
    }
}

pub async fn forget(account: String) -> Result<()> {
    tokio::task::spawn_blocking(move || {
        let id = format!("{:x}", Sha256::digest(account.as_bytes()));
        keyring::Entry::new("Elsewhere", &id)?.delete_credential()
    })
    .await?
    .context("No saved credential could be removed from the system keychain.")
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
#[tokio::test]
#[ignore = "requires an unlocked test keychain or a private Secret Service"]
async fn isolated_keychain() -> Result<()> {
    anyhow::ensure!(
        std::env::var("ELSEWHERE_KEYCHAIN_TEST").as_deref() == Ok("isolated"),
        "Use a dedicated test keychain and set ELSEWHERE_KEYCHAIN_TEST=isolated"
    );
    let site = format!("sftp://test@{}.invalid:22#fixture", fastrand::u64(..));
    let credential =
        Credential::resolve(Answer::Remember("example".to_owned().into()), &site).await?;
    let pending = credential.pending().unwrap();
    assert!(Credential::resolve(Answer::Saved, &site).await.is_err());
    pending.commit().await?;
    let saved = Credential::resolve(Answer::Saved, &site).await;
    let unrelated = Credential::resolve(Answer::Saved, &format!("{site}-other-key")).await;
    forget(site.clone()).await?;
    assert_eq!(saved?.value.as_str(), "example");
    assert!(unrelated.is_err());
    assert!(Credential::resolve(Answer::Saved, &site).await.is_err());
    Ok(())
}
