//! Presentation policy for SSH suggestions. Inputs are parsed local hints
//! and outcomes of user-requested connections. No resolver, transport, or
//! writer is available here. The original alias always selects the route.
use engine::hosts::Host;
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;

#[derive(Default)]
pub struct Catalog {
    entries: HashMap<String, Entry>,
    failures: HashMap<String, u8>,
    pub hidden: usize,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub address: String,
    pub tailnet: bool,
    pub reason: Option<Reason>,
}

impl Entry {
    pub fn description(&self, alias: &str) -> String {
        let mut text = if self.address == alias {
            alias.to_owned()
        } else {
            format!("{alias}  {}", self.address)
        };
        if let Some(reason) = &self.reason {
            text.push_str(&format!("  {}", reason.explanation()));
        }
        text
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Reason {
    Alternate(String),
    Loopback,
    Directive,
    Unresolved,
}

impl Reason {
    pub fn explanation(&self) -> String {
        match self {
            Self::Alternate(name) => format!("Same address as {name}"),
            Self::Loopback => "Local endpoint".into(),
            Self::Directive => "Looks like an SSH directive".into(),
            Self::Unresolved => "Name lookup failed twice this session".into(),
        }
    }
}

fn canonical(name: &str) -> String {
    name.trim_end_matches('.').to_ascii_lowercase()
}

/// Only strip a machine's tailnet domain. Keep a bare suffix, URLs, other
/// domains, and strings that merely contain a tailnet address intact.
pub fn tailnet_name(name: &str) -> Option<&str> {
    let name = name.trim_end_matches('.');
    let (machine, domain) = name.split_once('.')?;
    let domain = domain.to_ascii_lowercase();
    let tail = domain.strip_suffix(".ts.net")?;
    let label =
        |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    (label(machine) && label(tail)).then_some(machine)
}

fn internal(host: &Host, endpoint: &str) -> Option<Reason> {
    if endpoint == "localhost" || endpoint.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback()) {
        return Some(Reason::Loopback);
    }
    if host.hostname.is_none()
        && host.user.is_none()
        && host.port.is_none()
        && matches!(
            endpoint,
            "setenv"
                | "sendenv"
                | "hostname"
                | "identityfile"
                | "proxycommand"
                | "proxyjump"
                | "include"
                | "match"
                | "controlpath"
                | "controlmaster"
                | "identitiesonly"
        )
    {
        return Some(Reason::Directive);
    }
    None
}

impl Catalog {
    pub fn entry(&self, alias: &str) -> Option<&Entry> {
        self.entries.get(alias)
    }

    pub fn rebuild(&mut self, hosts: &[Host]) {
        let old = std::mem::take(&mut self.entries);
        self.hidden = 0;
        // A shorter alias is preferable to its generated FQDN. A deliberate
        // alternate is still independently selectable even with matching hints.
        let mut ordered: Vec<_> = hosts.iter().collect();
        ordered.sort_by_cached_key(|h| {
            let alias = canonical(&h.alias);
            let name = h.hostname.as_deref().and_then(tailnet_name);
            (
                tailnet_name(&alias).is_some(),
                !name.is_some_and(|n| n.eq_ignore_ascii_case(&alias)),
                alias.len(),
                alias,
            )
        });
        let mut seen = HashMap::new();
        let mut labels = HashSet::new();
        for host in ordered {
            let alias = &host.alias;
            let name = host.hostname.as_ref().unwrap_or(alias);
            let endpoint = canonical(name);
            let address = host.detail();
            let address = if address.is_empty() {
                alias.clone()
            } else {
                address
            };
            if old.get(alias).is_none_or(|entry| entry.address != address) {
                self.failures.remove(alias);
            }
            let mut reason = internal(host, &endpoint);
            if self.failures.get(alias).copied().unwrap_or_default() >= 2 {
                reason = Some(Reason::Unresolved);
            }
            if reason.is_none() && !alias.contains("://") {
                let key = (endpoint, host.user.as_deref(), host.port.unwrap_or(22));
                let primary = seen.entry(key).or_insert(alias);
                if *primary != alias {
                    reason = Some(Reason::Alternate((*primary).clone()))
                }
            }
            let tailnet = tailnet_name(name).is_some() || tailnet_name(alias).is_some();
            let short = tailnet_name(alias).unwrap_or(alias);
            // Never make two distinct machines indistinguishable by shortening.
            let name = if reason.is_some() || !labels.insert(canonical(short)) {
                alias.as_str()
            } else {
                short
            };
            self.hidden += usize::from(reason.is_some());
            self.entries.insert(
                alias.clone(),
                Entry {
                    name: name.into(),
                    tailnet,
                    address,
                    reason,
                },
            );
        }
        self.failures
            .retain(|alias, _| self.entries.contains_key(alias));
    }

    /// A timeout, refused password, sleeping device, cancellation or temporary
    /// network outage says nothing about whether an alias is obsolete.
    pub fn outcome(&mut self, hosts: &[Host], host: &str, error: Option<&str>) {
        if !self.entries.contains_key(host) {
            return;
        }
        let changed = match error {
            Some(message) => {
                let text = message.to_ascii_lowercase();
                if ![
                    "could not resolve hostname",
                    "name or service not known",
                    "nodename nor servname provided",
                    "no such host is known",
                ]
                .iter()
                .any(|s| text.contains(s))
                    || text.contains("temporary failure")
                {
                    return;
                }
                let fails = self.failures.entry(host.into()).or_default();
                *fails = fails.saturating_add(1);
                *fails == 2
            }
            None => self.failures.remove(host).is_some(),
        };
        if changed {
            self.rebuild(hosts);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn route(alias: &str) -> Host {
        Host {
            alias: alias.into(),
            hostname: Some("HELM.tailabc.ts.net.".into()),
            user: Some("sam".into()),
            ..Default::default()
        }
    }
    #[test]
    fn address_hints_only_group_the_same_login_and_port() {
        let mut other = route("operator");
        other.user = Some("op".into());
        let mut ssh = route("alternate-port");
        ssh.port = Some(2222);
        let routes = [
            route("helm-control"),
            route("helm.tailabc.ts.net"),
            route("helm"),
            other,
            ssh,
        ];
        let mut catalog = Catalog::default();
        catalog.rebuild(&routes);
        assert_eq!(catalog.hidden, 2);
        assert!(catalog.entry("helm").unwrap().tailnet);
        assert_eq!(
            catalog.entry("helm-control").unwrap().reason,
            Some(Reason::Alternate("helm".into()))
        );
        assert!(catalog.entry("operator").unwrap().reason.is_none());
        assert_eq!(routes[0].alias, "helm-control");
    }
    #[test]
    fn reversible_local_diagnosis_keeps_temporary_failures_visible() {
        let mut c = Catalog::default();
        let mut h = [route("lab")];
        c.rebuild(&h);
        for problem in [
            "permission denied",
            "timed out",
            "temporary failure",
            "Could not resolve hostname lab",
        ] {
            c.outcome(&h, "lab", Some(problem));
        }
        assert_eq!(c.hidden, 0);
        c.outcome(&h, "lab", Some("could not resolve hostname lab"));
        assert_eq!(c.hidden, 1);
        c.outcome(&h, "lab", None);
        assert_eq!(c.hidden, 0);
        for _ in 0..2 {
            c.outcome(&h, "lab", Some("name or service not known"));
        }
        h[0].hostname = Some("new.example".into());
        c.rebuild(&h);
        assert_eq!(c.hidden, 0);
    }
    #[test]
    fn presentation_never_shortens_unrelated_domains() {
        assert_eq!(tailnet_name("helm.tailabc.TS.NET."), Some("helm"));
        for name in [
            "foo.ts.net",
            "foo.tailabc.ts.net.invalid",
            "a..ts.net",
            "sftp://a.b.ts.net",
        ] {
            assert_eq!(tailnet_name(name), None);
        }
    }
}
