//! Discover literal names for the picker only. OpenSSH resolves the actual
//! connection, including Match conditions, wildcard defaults and jump hosts.
use anyhow::{Result, bail, ensure};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub struct Destination {
    pub host: String,
    pub port: Option<u16>,
}

impl Destination {
    pub fn parse(input: &str) -> Result<Self> {
        let input = input.trim();
        let (user, address) = match input.rsplit_once('@') {
            Some((user, host)) => {
                ensure!(
                    !user.is_empty()
                        && !user.starts_with('-')
                        && user
                            .chars()
                            .all(|c| c.is_alphanumeric() || "._-+\\".contains(c)),
                    "Invalid SSH username"
                );
                (format!("{user}@"), host)
            }
            None => (String::new(), input),
        };
        let (host, port) = if let Some(ip) = address.strip_prefix('[') {
            let Some((ip, rest)) = ip.split_once(']') else {
                bail!("Missing closing IPv6 bracket")
            };
            ensure!(ip.contains(':'), "Expected an IPv6 address");
            (
                ip,
                if rest.is_empty() {
                    None
                } else {
                    Some(
                        rest.strip_prefix(':')
                            .ok_or_else(|| anyhow::anyhow!("Expected :port"))?,
                    )
                },
            )
        } else if address.matches(':').count() == 1 {
            let (name, port) = address.split_once(':').unwrap();
            (name, Some(port))
        } else {
            (address, None)
        };
        ensure!(
            !host.is_empty()
                && !host.starts_with('-')
                && host
                    .chars()
                    .all(|c| c.is_alphanumeric() || "._-:%".contains(c)),
            "Enter an SSH alias or [user@]host[:port]"
        );
        if host.contains(':') {
            ensure!(
                host.split('%')
                    .next()
                    .unwrap()
                    .parse::<std::net::Ipv6Addr>()
                    .is_ok(),
                "Invalid IPv6 address"
            );
        }
        let port = match port {
            None => None,
            Some(s) => Some(
                s.parse::<u16>()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| anyhow::anyhow!("Port must be between 1 and 65535"))?,
            ),
        };
        Ok(Self {
            host: format!("{user}{host}"),
            port,
        })
    }
}

#[derive(Default, Debug)]
pub struct Host {
    pub alias: String,
    // Optional literal hints only. Never resolve a host or evaluate Match exec
    // while drawing the chooser.
    pub hostname: Option<String>,
    pub port: Option<u16>,
    pub user: Option<String>,
}

impl Host {
    pub fn detail(&self) -> String {
        if self.hostname.is_none() && self.user.is_none() && self.port.is_none() {
            return String::new();
        }
        let mut address = String::new();
        if let Some(user) = &self.user {
            address.push_str(user);
            address.push('@');
        }
        address.push_str(self.hostname.as_ref().unwrap_or(&self.alias));
        if let Some(port) = self.port {
            address.push_str(&format!(":{port}"));
        }
        address
    }
}

pub fn discover() -> Vec<Host> {
    let Some(home) = dirs::home_dir() else {
        return vec![];
    };
    #[cfg(windows)]
    let system =
        PathBuf::from(std::env::var_os("PROGRAMDATA").unwrap_or_else(|| "C:\\ProgramData".into()))
            .join("ssh");
    #[cfg(not(windows))]
    let system = PathBuf::from("/etc/ssh");
    let user = home.join(".ssh");
    let mut list = Aliases::default();
    list.visit(&user.join("config"), &user, &home, 0);
    list.visit(&system.join("ssh_config"), &system, &home, 0);
    list.names.into_values().collect()
}

#[derive(Default)]
struct Aliases {
    names: BTreeMap<String, Host>,
    visited: HashSet<PathBuf>,
}

impl Aliases {
    fn visit(&mut self, path: &Path, base: &Path, home: &Path, depth: u8) {
        if depth > 16 || !path.is_file() || !self.visited.insert(path.to_owned()) {
            return;
        }
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        let mut block = Vec::new();
        for line in text.lines() {
            let line = line.trim_start();
            let Some((key, rest)) = line.split_once(|c: char| c.is_whitespace() || c == '=') else {
                continue;
            };
            let rest = rest.trim_start().trim_start_matches('=');
            if key.eq_ignore_ascii_case("host") {
                block.clear();
                for name in shlex::split(rest).unwrap_or_default() {
                    if Destination::parse(&name).is_ok() {
                        let key = name.to_lowercase();
                        block.push(key.clone());
                        self.names.entry(key).or_insert_with(|| Host {
                            alias: name,
                            ..Default::default()
                        });
                    }
                }
            } else if key.eq_ignore_ascii_case("match") {
                block.clear();
            } else if key.eq_ignore_ascii_case("include") {
                // Preserve Windows path separators through shell-style tokenization.
                #[cfg(windows)]
                let normalized = rest.replace('\\', "/");
                #[cfg(windows)]
                let rest = normalized.as_str();
                for pattern in shlex::split(rest).unwrap_or_default() {
                    let path = match pattern
                        .strip_prefix("~/")
                        .or_else(|| pattern.strip_prefix("%d/"))
                    {
                        Some(suffix) => home.join(suffix),
                        None => base.join(pattern),
                    };
                    if let Ok(files) = glob::glob(&path.to_string_lossy()) {
                        for file in files.flatten() {
                            self.visit(&file, base, home, depth + 1);
                        }
                    }
                }
                block.clear();
            } else if !block.is_empty() {
                let key = key.to_ascii_lowercase();
                if !matches!(key.as_str(), "user" | "hostname" | "port") {
                    continue;
                }
                let Some(value) = shlex::split(rest).and_then(|v| v.into_iter().next()) else {
                    continue;
                };
                if value.contains(['%', '$']) {
                    continue;
                }
                for alias in &block {
                    let Some(host) = self.names.get_mut(alias) else {
                        continue;
                    };
                    match key.as_str() {
                        "hostname" if host.hostname.is_none() => {
                            host.hostname = Some(value.clone())
                        }
                        "user" if host.user.is_none() => host.user = Some(value.clone()),
                        "port" if host.port.is_none() => host.port = value.parse().ok(),
                        _ => (),
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destinations() {
        for (input, host, port) in [
            ("prod", "prod", None),
            (" dev@lab:2202 ", "dev@lab", Some(2202)),
            ("kim@[2001:db8::1]:22", "kim@2001:db8::1", Some(22)),
            ("::1", "::1", None),
        ] {
            assert_eq!(
                Destination::parse(input).unwrap(),
                Destination {
                    host: host.to_owned(),
                    port
                }
            );
        }
        for bad in [
            "-V",
            "",
            "*",
            "!lab",
            "lab:0",
            "lab:65536",
            "user@-host",
            "a\nb",
            "host/dir",
            "u@@host",
            "a:b:c",
        ] {
            assert!(Destination::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn includes_support_absolute_paths_and_the_home_token() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path();
        let base = home.join(".ssh");
        let config = base.join("config");
        std::fs::create_dir(&base)?;
        let extra = home.join("work machines");
        std::fs::write(&extra, "Host Work\nUser someone\n")?;
        std::fs::write(home.join("personal"), "Host Home\n")?;
        std::fs::write(
            &config,
            format!("Include \"{}\" %d/personal\n", extra.display()),
        )?;
        let mut aliases = Aliases::default();
        aliases.visit(&config, &base, home, 0);
        assert_eq!(aliases.names["work"].detail(), "someone@Work");
        assert_eq!(aliases.names["home"].alias, "Home");
        Ok(())
    }

    #[test]
    fn aliases_are_literal_sorted_deduplicated_and_cycle_safe() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let base = home.join(".ssh");
        std::fs::create_dir_all(base.join("hosts d")).unwrap();
        std::fs::write(base.join("config"), "HOST=Dev dev !skip *.net a? # ignore\nInclude \"hosts d/*\"\nHost *\n  HostName internal\n").unwrap();
        std::fs::write(
            base.join("hosts d/one"),
            "include ~/.ssh/config\nhost ci qa\n  HostName example.org\n  User dev\n  Port 2222\nMatch all\n  User other",
        )
        .unwrap();
        let mut aliases = Aliases::default();
        aliases.visit(&base.join("config"), &base, home, 0);
        assert_eq!(aliases.names["dev"].detail(), "");
        assert_eq!(aliases.names["ci"].detail(), "dev@example.org:2222");
        assert_eq!(
            aliases
                .names
                .into_values()
                .map(|h| h.alias)
                .collect::<Vec<_>>(),
            ["ci", "Dev", "qa"]
        );
    }
}
