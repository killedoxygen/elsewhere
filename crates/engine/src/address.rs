//! Parse addresses once, regardless of how the user opened a destination.
pub mod service;
pub mod wsl;

use crate::hosts::Destination;
use anyhow::{Result, bail, ensure};
use percent_encoding::percent_decode_str;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub host: String,
    pub path: Option<String>,
    pub local: Option<PathBuf>,
    pub linked: bool,
}

impl Request {
    /// Open a known host, optionally at a specific folder.
    pub fn new(host: impl Into<String>, path: Option<String>) -> Self {
        Self {
            host: host.into(),
            path,
            ..Self::default()
        }
    }

    pub fn address(&self) -> String {
        self.path.as_ref().map_or_else(
            || self.host.clone(),
            |path| service::format_address(&self.host, path),
        )
    }
    pub fn parse(raw: &str) -> Result<Self> {
        let raw = raw.trim();
        if service::Protocol::from_address(raw).is_some() {
            return Ok(service::Address::parse(raw)?.request());
        }
        let (prefix, raw) = wsl::split(raw)?;
        let url = raw.starts_with("sftp://") || raw.starts_with("ssh://");
        if !url
            && raw
                .split_once("://")
                .is_some_and(|(scheme, _)| !scheme.contains(['/', ':']))
        {
            bail!("Unsupported protocol. Choose SFTP, FTP, FTPS, WebDAV or S3.");
        }
        let (authority, path) = if url {
            let rest = raw.split_once("://").unwrap().1;
            ensure!(
                !rest.contains(['?', '#']),
                "Encode ? and # in the folder URL."
            );
            let split = rest.find('/').unwrap_or(rest.len());
            let path = percent_decode_str(&rest[split..])
                .decode_utf8()?
                .into_owned();
            let path = if path == "/~" || path.starts_with("/~/") {
                path[1..].into()
            } else {
                path
            };
            (&rest[..split], path)
        } else {
            split_path(raw)
        };
        let destination = Destination::parse(authority)?;
        if path.contains(['\0', '\n', '\r']) {
            bail!("Invalid folder path")
        }
        let host = if destination.port.is_some() {
            authority.to_owned()
        } else {
            destination.host
        };
        Ok(Self::new(
            format!("{prefix}{host}"),
            (!path.is_empty()).then_some(path),
        ))
    }
}
// A numeric suffix is a port. Brackets keep the colons in IPv6
// addresses out of the host/path split.
fn split_path(raw: &str) -> (&str, String) {
    let slash = raw.find('/').unwrap_or(raw.len());
    let head = &raw[..slash];
    let begin = head.find(']').map_or(0, |i| i + 1);
    let suffix = &head[begin..];
    if let Some((_, tail)) = suffix.split_once(':') {
        let start = head.len() - tail.len();
        let boundary = match tail.split_once(':') {
            Some((port, _))
                if port.parse::<u16>().is_ok()
                    && head
                        .rsplit('@')
                        .next()
                        .is_none_or(|a| a.parse::<std::net::Ipv6Addr>().is_err()) =>
            {
                Some(start + port.len())
            }
            None if tail.is_empty() || !tail.bytes().all(|c| c.is_ascii_digit()) => Some(start - 1),
            _ => None,
        };
        if let Some(pos) = boundary {
            return (&head[..pos], raw[pos + 1..].into());
        }
    }
    (head, raw[slash..].into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses() {
        for (raw, host, path) in [
            ("studio:~/sites/atlas", "studio", "~/sites/atlas"),
            (
                "sftp://sam@[::1]:2200/my%20files",
                "sam@[::1]:2200",
                "/my files",
            ),
            ("user@dev:3333:/sites", "user@dev:3333", "/sites"),
            ("ssh://studio/~/docs", "studio", "~/docs"),
            ("wsl://Ubuntu/studio:~/src", "wsl://Ubuntu/studio", "~/src"),
            ("studio:src/lib", "studio", "src/lib"),
            ("[::1]:2200:~/x", "[::1]:2200", "~/x"),
            ("studio:2200/dir", "studio:2200", "/dir"),
            ("studio:/", "studio", "/"),
            ("[2001:db8::1]:/tmp", "2001:db8::1", "/tmp"),
        ] {
            let r = Request::parse(raw).unwrap();
            assert_eq!(r.host, host);
            assert_eq!(r.path.unwrap(), path);
        }
        for bad in [
            "gopher://server.test",
            "sftp://a:secret@host/a",
            "-V",
            "sftp://host/%00",
            "wsl://../host",
            "host:99999",
            "sftp://host/#bad",
        ] {
            assert!(Request::parse(bad).is_err(), "{bad}");
        }
    }
}
