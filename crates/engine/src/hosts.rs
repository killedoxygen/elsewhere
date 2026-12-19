//! Resolve literal HostName, User and Port directives for built-in SSH.
//! Leave dynamic routes, policy directives and jump hosts to OpenSSH.
use anyhow::{Result, bail, ensure};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub struct Destination {
    pub host: String,
    pub port: Option<u16>,
}

impl Destination {
    pub(crate) fn user_host(&self) -> (Option<&str>, &str) {
        match self.host.split_once('@') {
            Some((user, host)) => (Some(user), host),
            None => (None, &self.host),
        }
    }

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

#[derive(Default, Debug, Clone)]
pub struct Host {
    pub alias: String,
    // Optional literal hints only. Never resolve a host or evaluate Match exec
    // while drawing the chooser.
    pub hostname: Option<String>,
    pub port: Option<u16>,
    pub user: Option<String>,
    pub managed: bool,
}

impl Host {
    pub fn resolve(&self, typed: &Destination) -> Option<Destination> {
        if self.managed {
            return None;
        }
        let name = self.hostname.as_ref()?;
        let login = typed.user_host().0.or(self.user.as_deref());
        let target = login.map_or_else(|| name.clone(), |user| format!("{user}@{name}"));
        let mut parsed = Destination::parse(&target).ok()?;
        if parsed.port.is_some() || name.contains('@') {
            return None;
        }
        parsed.port = typed.port.or(self.port);
        Some(parsed)
    }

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
    discover_at(&home, &system)
}

pub fn discover_at(home: &Path, system: &Path) -> Vec<Host> {
    let user = home.join(".ssh");
    let mut list = Aliases::default();
    list.visit(&user.join("config"), &user, home, 0);
    list.visit(&system.join("ssh_config"), system, home, 0);
    list.names
        .into_values()
        .map(|mut host| {
            host.managed |= list.managed;
            host
        })
        .collect()
}

#[derive(Default)]
struct Aliases {
    names: BTreeMap<String, Host>,
    visited: HashSet<PathBuf>,
    managed: bool,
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
        let mut wildcard = true;
        for line in text.lines() {
            let line = line.trim_start();
            let Some((key, rest)) = line.split_once(|c: char| c.is_whitespace() || c == '=') else {
                continue;
            };
            let rest = rest.trim_start().trim_start_matches('=');
            if key.eq_ignore_ascii_case("host") {
                block.clear();
                wildcard = false;
                for name in shlex::split(rest).unwrap_or_default() {
                    wildcard |= name.contains(['*', '?', '!']);
                    // A name that starts with a dot is a rule some tool installed
                    // (systemd ships `.host`), not a machine anyone connects to.
                    if !name.starts_with('.') && Destination::parse(&name).is_ok() {
                        let key = name.to_lowercase();
                        block.push(key.clone());
                        self.names.entry(key).or_insert_with(|| Host {
                            alias: name,
                            ..Default::default()
                        });
                    }
                }
            } else if key.eq_ignore_ascii_case("match") {
                self.managed = true;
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
            } else if !key.starts_with('#') {
                let key = key.to_ascii_lowercase();
                // Do not partially apply a route containing policy or dynamic rules.
                let value = shlex::split(rest)
                    .and_then(|v| v.into_iter().next())
                    .unwrap_or_default();
                if wildcard
                    && (base == home.join(".ssh")
                        || !matches!(
                            key.as_str(),
                            "sendenv" | "hashknownhosts" | "gssapiauthentication"
                        ))
                {
                    self.managed = true;
                }
                if value.is_empty()
                    || value.contains(['%', '$'])
                    || !matches!(key.as_str(), "user" | "hostname" | "port")
                    || (key == "port" && !value.parse::<u16>().is_ok_and(|p| p > 0))
                {
                    for alias in &block {
                        if let Some(host) = self.names.get_mut(alias) {
                            host.managed = true;
                        }
                    }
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
mod tests;
