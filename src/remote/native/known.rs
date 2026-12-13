//! Consult the user's default known_hosts read-only. Never execute SSH
//! configuration directives. Policy-managed routes can use system OpenSSH.
use super::LoginStopped;
use anyhow::{Context, Result, ensure};
use ring::hmac;
use russh::keys::{
    HashAlg,
    ssh_key::known_hosts::{Entry, HostPatterns, Marker},
};
use std::{
    io::{BufRead, BufReader, ErrorKind},
    path::Path,
};

fn matches_host(patterns: HostPatterns, address: &str) -> Result<bool> {
    match patterns {
        HostPatterns::HashedName { salt, hash } => {
            // OpenSSH's |1| format specifies HMAC-SHA1 for *hostnames*.
            let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &salt);
            Ok(hmac::verify(&key, address.as_bytes(), &hash).is_ok())
        }
        HostPatterns::Patterns(patterns) => {
            let mut positive = false;
            for pattern in patterns {
                let negative = pattern.starts_with('!');
                let name = pattern
                    .strip_prefix('!')
                    .unwrap_or(&pattern)
                    .to_ascii_lowercase();
                // Only * and ? are wildcards. Brackets delimit hosts with ports.
                let name = name.chars().fold(String::new(), |mut s, c| {
                    match c {
                        '[' => s.push_str("[[]"),
                        ']' => s.push_str("[]]"),
                        c => s.push(c),
                    }
                    s
                });
                if glob::Pattern::new(&name)?.matches(address) {
                    if negative {
                        return Ok(false);
                    }
                    positive = true;
                }
            }
            Ok(positive)
        }
    }
}

pub(super) fn check(path: &Path, host: &str, port: u16, fingerprint: &str) -> Result<Option<bool>> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).context("Could not read ~/.ssh/known_hosts"),
    };
    let address = if port == 22 {
        host.to_owned()
    } else {
        format!("[{host}]:{port}")
    };
    let mut matched = None;
    for line in BufReader::new(file).split(b'\n') {
        let line = line?;
        let line = String::from_utf8_lossy(&line);
        let mut words = line.split_whitespace();
        let Some(first) = words.next() else { continue };
        if first.starts_with('#') {
            continue;
        }
        let hosts = if first.starts_with('@') {
            words.next().context("Incomplete known_hosts entry")?
        } else {
            first
        };
        if !matches_host(hosts.parse()?, &address)? {
            continue;
        }
        let entry: Entry = line.parse().context(
            "Unsupported known_hosts entry for this host. Select system OpenSSH in Settings.",
        )?;
        let same = entry.public_key().fingerprint(HashAlg::Sha256).to_string() == fingerprint;
        match entry.marker() {
            Some(Marker::Revoked) => ensure!(
                !same,
                LoginStopped(format!(
                    "The host key for {address} was revoked. Contact the server administrator."
                ))
            ),
            Some(Marker::CertAuthority) => {
                return Err(LoginStopped(
                    "This host has a certificate authority. Select system OpenSSH in Settings."
                        .into(),
                )
                .into());
            }
            None => matched = Some(matched.unwrap_or(false) || same),
        }
    }
    Ok(matched)
}

#[cfg(test)]
mod tests {
    use super::*;
    use russh::keys::{PrivateKey, ssh_key::private::Ed25519Keypair};
    use std::io::Write;

    #[test]
    fn address_patterns_and_hashed_names() -> Result<()> {
        assert!(matches_host("foo,*.TEST,!bar.test".parse()?, "foo.test")?);
        assert!(!matches_host("*.test,!bar.test".parse()?, "bar.test")?);
        assert!(matches_host("[::1]:2200".parse()?, "[::1]:2200")?);
        assert!(!matches_host("[::1]:2200".parse()?, "::1")?);
        let hashed = "|1|YWFhYWFhYWFhYWFhYWFhYWFhYWE=|AlSxvb2X6etZDkm9vvOpLwGyGGY=";
        assert!(matches_host(hashed.parse()?, "server.test")?);
        assert!(!matches_host(hashed.parse()?, "other.test")?);
        Ok(())
    }

    #[test]
    fn revoked_beats_a_previous_match_and_ca_requires_system() -> Result<()> {
        let mut file = tempfile::NamedTempFile::new()?;
        let key = PrivateKey::from(Ed25519Keypair::from_seed(&[4; 32]));
        let public = key.public_key().to_openssh()?;
        let fingerprint = key.public_key().fingerprint(HashAlg::Sha256).to_string();
        writeln!(file, "  server.test\t {public}")?;
        assert_eq!(
            check(file.path(), "server.test", 22, &fingerprint)?,
            Some(true)
        );
        assert_eq!(
            check(file.path(), "server.test", 22, "different")?,
            Some(false)
        );
        assert_eq!(check(file.path(), "server.test", 2200, &fingerprint)?, None);
        writeln!(file, "@revoked *.test {public}")?;
        assert!(check(file.path(), "server.test", 22, &fingerprint).is_err());
        writeln!(file, "@cert-authority [server.test]:2200 {public}")?;
        assert!(check(file.path(), "server.test", 2200, &fingerprint).is_err());
        Ok(())
    }
}
