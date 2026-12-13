//! Authenticate only after the SSH handshake has verified the server key.
//! The user selects an identity. Never walk a user's private keys on disk.
use super::{Answer, Handle, LoginStopped, Question, prompt::Prompter};
use anyhow::{Context, Result, bail, ensure};
use russh::{
    MethodKind,
    client::{AuthResult, KeyboardInteractiveAuthResponse as Step},
    keys::{
        self, PrivateKeyWithHashAlg,
        agent::{AgentIdentity, client::AgentClient},
    },
};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::time::timeout;
use zeroize::Zeroizing;

const REPLY: Duration = Duration::from_secs(30);

pub(super) struct Login {
    pub pending: Option<crate::remote::vault::Pending>,
    pub signer: Option<PrivateKeyWithHashAlg>,
}

pub(super) async fn login(
    handle: &mut Handle,
    user: &str,
    ui: &Prompter,
    account: &str,
) -> Result<Login> {
    let mut signer = None;
    let mut pending: Option<crate::remote::vault::Pending> = None;
    let mut result = timeout(REPLY, handle.authenticate_none(user)).await??;
    for step in 0..5 {
        let AuthResult::Failure {
            remaining_methods,
            partial_success,
        } = result
        else {
            break;
        };
        let password = remaining_methods.contains(&MethodKind::Password);
        let key = remaining_methods.contains(&MethodKind::PublicKey);
        let interactive = remaining_methods.contains(&MethodKind::KeyboardInteractive);
        ensure!(
            password || key || interactive,
            "This server needs another sign-in method. Try system OpenSSH in Settings."
        );
        let answer = if interactive && !password && !key {
            Answer::Interactive
        } else {
            ui.ask(Question::Login {
                password,
                key,
                interactive,
                second_factor: partial_success,
            })
            .await?
        };
        result = match answer {
            answer @ (Answer::Secret(_) | Answer::Remember(_) | Answer::Saved) if password => {
                let mut credential =
                    crate::remote::vault::Credential::resolve(answer, account).await?;
                pending = credential.pending();
                timeout(
                    REPLY,
                    handle.authenticate_password(user, std::mem::take(&mut *credential.value)),
                )
                .await??
            }
            Answer::Key(path) if key => {
                let key = read_key(path, ui).await?;
                let hash = handle.best_supported_rsa_hash().await?.flatten();
                let key = PrivateKeyWithHashAlg::new(Arc::new(key), hash);
                let reply =
                    timeout(REPLY, handle.authenticate_publickey(user, key.clone())).await??;
                // Only a completed single-step key login can be repeated
                // without prompting or retaining a password.
                if step == 0 && reply.success() {
                    signer = Some(key);
                }
                reply
            }
            Answer::Agent if key => agent(handle, user, ui).await?,
            Answer::Interactive if interactive => keyboard(handle, user, ui).await?,
            _ => bail!("That sign-in method is unavailable for this account."),
        };
        if let AuthResult::Failure {
            partial_success: false,
            ..
        } = result
        {
            bail!("Permission denied. Check the account name and sign-in method.");
        }
    }
    ensure!(
        result.success(),
        "The server requested too many sign-in steps."
    );
    Ok(Login { pending, signer })
}

async fn read_key(path: PathBuf, ui: &Prompter) -> Result<keys::PrivateKey> {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let pem = tokio::task::spawn_blocking(move || -> Result<_> {
        use std::io::Read;
        let mut contents = Zeroizing::new(String::new());
        let file = std::fs::File::open(path).context("Could not open the selected private key")?;
        ensure!(file.metadata()?.is_file(), "Choose a regular key file.");
        const LIMIT: u64 = 1024 * 1024;
        file.take(LIMIT + 1).read_to_string(&mut contents)?;
        ensure!(
            contents.len() as u64 <= LIMIT,
            "The selected key exceeds 1 MiB."
        );
        Ok(contents)
    })
    .await??;
    let pem = Arc::new(pem);
    let decode = |pass: Option<Zeroizing<String>>| {
        let bytes = pem.clone();
        tokio::task::spawn_blocking(move || {
            keys::decode_secret_key(&bytes, pass.as_ref().map(|p| p.as_str()))
        })
    };
    // PKCS#8 and PuTTY declare encryption in their envelope. Decoding
    // without a passphrase can return a format error for these keys.
    let encrypted = pem
        .lines()
        .any(|s| s == "-----BEGIN ENCRYPTED PRIVATE KEY-----")
        || (pem.trim_start().starts_with("PuTTY-User-Key-File-")
            && pem.lines().any(|s| {
                s.strip_prefix("Encryption: ")
                    .is_some_and(|v| v.trim() != "none")
            }));
    match if encrypted {
        Err(keys::Error::KeyIsEncrypted)
    } else {
        decode(None).await?
    } {
        Err(keys::Error::KeyIsEncrypted) => {
            let pass = ui.secret(Question::Passphrase(name)).await?;
            decode(Some(pass))
                .await?
                .context("Could not unlock this key")
        }
        other => other.context("Choose a supported SSH private key"),
    }
}

async fn agent(handle: &mut Handle, user: &str, ui: &Prompter) -> Result<AuthResult> {
    #[cfg(unix)]
    let agent = AgentClient::connect_env();
    #[cfg(windows)]
    let agent = AgentClient::connect_named_pipe(r"\\.\pipe\openssh-ssh-agent");
    let mut agent = timeout(REPLY, agent)
        .await?
        .context("Could not reach the SSH agent")?;
    let identities = timeout(REPLY, agent.request_identities()).await??;
    let keys: Vec<_> = identities
        .into_iter()
        .filter_map(|id| match id {
            AgentIdentity::PublicKey { key, .. } => Some(key),
            AgentIdentity::Certificate { .. } => None,
        })
        .collect();
    ensure!(
        !keys.is_empty(),
        "No ordinary keys are available from the SSH agent. For certificates, select system OpenSSH."
    );
    let descriptions = keys
        .iter()
        .map(|k| {
            format!(
                "{}  {}",
                k.algorithm(),
                k.fingerprint(keys::HashAlg::Sha256)
            )
        })
        .collect();
    let Answer::Identity(i) = ui.ask(Question::Identity(descriptions)).await? else {
        return Err(LoginStopped("Key selection canceled.".into()).into());
    };
    let key = keys.get(i).context("Unknown agent identity")?.clone();
    let hash = handle.best_supported_rsa_hash().await?.flatten();
    Ok(timeout(
        Duration::from_secs(120),
        handle.authenticate_publickey_with(user, key, hash, &mut agent),
    )
    .await??)
}

async fn keyboard(handle: &mut Handle, user: &str, ui: &Prompter) -> Result<AuthResult> {
    let mut step = timeout(
        REPLY,
        handle.authenticate_keyboard_interactive_start(user, None),
    )
    .await??;
    for _ in 0..12 {
        match step {
            Step::Success => return Ok(AuthResult::Success),
            Step::Failure {
                remaining_methods,
                partial_success,
            } => {
                return Ok(AuthResult::Failure {
                    remaining_methods,
                    partial_success,
                });
            }
            Step::InfoRequest {
                instructions,
                prompts,
                ..
            } => {
                ensure!(
                    prompts.len() <= 12,
                    "Too many sign-in questions from the server."
                );
                let mut responses = Vec::new();
                for prompt in prompts {
                    let mut answer = ui
                        .secret(Question::Interactive {
                            instruction: instructions.chars().take(360).collect(),
                            label: prompt.prompt.chars().take(160).collect(),
                        })
                        .await?;
                    responses.push(std::mem::take(&mut *answer));
                }
                step = timeout(
                    REPLY,
                    handle.authenticate_keyboard_interactive_respond(responses),
                )
                .await??;
            }
        }
    }
    bail!("Too many interactive sign-in steps.")
}
