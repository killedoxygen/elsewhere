//! Local paths and connection destinations for the new tab picker.
use engine::{
    book::{Book, Pair},
    hosts::Host,
    tailscale::Device,
};

/// Where a candidate came from. Shown as the caption above its group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Local,
    Site,
    Saved(usize),
    Recent(usize),
    Config,
    Tailnet,
    /// Exactly what was typed, for a host listed nowhere.
    Typed,
}

/// Only unambiguous folder paths take precedence over a server or saved site.
/// Don't inspect the filesystem while typing, even for a network-mounted path.
pub fn local_path(raw: &str) -> Option<std::path::PathBuf> {
    let path = std::path::Path::new(raw.trim());
    if path.is_absolute() {
        return Some(path.to_owned());
    }
    let relative = path.strip_prefix("~").ok()?;
    Some(dirs::home_dir()?.join(relative))
}

impl Source {
    pub fn pair(self, book: &Book) -> Option<&Pair> {
        match self {
            Self::Recent(i) => book.recent.get(i),
            Self::Saved(i) => book.pairs.get(i),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub struct Candidate {
    pub name: String,
    pub address: String,
    /// The destination to open, before any typed login is put in front.
    pub destination: String,
    pub online: bool,
    pub source: Source,
}

/// Splits `user@host` into the login with its `@` and the rest.
pub fn split_login(value: &str) -> (&str, &str) {
    let value = value.trim();
    value
        .rfind('@')
        .map_or(("", value), |at| value.split_at(at + 1))
}

/// Hosts from the SSH config, then tailnet devices once they have been asked for,
/// then the typed text itself unless it already names a configured host.
pub fn candidates(hosts: &[Host], devices: Option<&[Device]>, raw: &str) -> Vec<Candidate> {
    let raw = raw.trim();
    let (_, query) = split_login(raw);
    let needle = query.to_lowercase();
    let matches = |s: &str| needle.is_empty() || s.to_lowercase().contains(&needle);
    // A name that starts with what was typed outranks one that merely contains it.
    let rank = |name: &str| !needle.is_empty() && !name.to_lowercase().starts_with(&needle);
    let mut rows: Vec<Candidate> = hosts
        .iter()
        .filter_map(|host| {
            let detail = host.detail();
            (matches(&host.alias) || matches(&detail)).then(|| Candidate {
                name: host.alias.clone(),
                address: detail,
                destination: host.alias.clone(),
                online: true,
                source: Source::Config,
            })
        })
        .collect();
    if !needle.is_empty() {
        rows.sort_by_cached_key(|row| rank(&row.name));
    }
    let configured_rows = rows.len();
    rows.extend(
        devices
            .unwrap_or_default()
            .iter()
            .filter(|d| matches(&d.name) || matches(&d.address) || matches(&d.dns))
            .map(|d| Candidate {
                name: d.name.clone(),
                address: if d.dns.is_empty() {
                    d.address.clone()
                } else {
                    d.dns.clone()
                },
                destination: d.address.clone(),
                online: d.online,
                source: Source::Tailnet,
            }),
    );
    rows[configured_rows..].sort_by_cached_key(|row| (!row.online, rank(&row.name)));
    let configured = rows
        .iter()
        .any(|r| r.source == Source::Config && r.destination == query);
    if !raw.is_empty() && !configured {
        rows.push(Candidate {
            name: raw.to_owned(),
            address: "SFTP".to_owned(),
            destination: raw.to_owned(),
            online: true,
            source: Source::Typed,
        });
    }
    rows
}

/// Saved pairs precede recent folders. Keep a single result for a pinned location.
pub fn with_places(
    book: &Book,
    hosts: &[Host],
    devices: Option<&[Device]>,
    raw: &str,
) -> Vec<Candidate> {
    if local_path(raw).is_some() {
        return vec![Candidate {
            name: raw.trim().to_owned(),
            address: String::new(),
            destination: raw.trim().to_owned(),
            source: Source::Local,
            online: true,
        }];
    }
    let needle = raw.trim().to_lowercase();
    let mut list = Vec::new();
    for site in &book.sites {
        if site.name.to_lowercase().contains(&needle)
            || site.address.to_lowercase().contains(&needle)
        {
            list.push(Candidate {
                name: site.name.clone(),
                address: site.address.clone(),
                destination: site.address.clone(),
                online: true,
                source: Source::Site,
            });
        }
    }
    for (saved, places) in [(true, &book.pairs), (false, &book.recent)] {
        for (index, pair) in places.iter().enumerate() {
            if !saved && book.pairs.iter().any(|p| p.same(pair)) {
                continue;
            }
            if !needle.is_empty()
                && ![
                    pair.name.as_str(),
                    &pair.label(),
                    &pair.local.display().to_string(),
                ]
                .iter()
                .any(|s| s.to_lowercase().contains(&needle))
            {
                continue;
            }
            list.push(Candidate {
                name: pair.name.clone(),
                address: format!("{} on {}", pair.remote, pair.host),
                destination: pair.label(),
                online: true,
                source: if saved {
                    Source::Saved(index)
                } else {
                    Source::Recent(index)
                },
            });
        }
    }
    list.extend(candidates(hosts, devices, raw));
    list
}

pub fn default_cursor(rows: &[Candidate], raw: &str) -> Option<usize> {
    if raw.trim().is_empty() {
        None
    } else {
        let (_, alias) = split_login(raw);
        if let Some(i) = rows
            .iter()
            .position(|r| r.source == Source::Config && r.destination == alias)
        {
            return Some(i);
        }
        if raw.starts_with("wsl://") && raw.ends_with('/') {
            return rows
                .iter()
                .position(|r| r.source == Source::Config && r.destination.starts_with(raw));
        }
        if raw.contains(['/', ':']) {
            return rows
                .iter()
                .position(|r| matches!(r.source, Source::Local | Source::Typed));
        }
        rows.iter().position(|r| r.online)
    }
}

/// The address to open for the highlighted row. A login typed before the `@` is kept,
/// so `alex@stu` on the row for studio connects as alex.
pub fn resolve(selected: Option<&Candidate>, raw: &str) -> Option<String> {
    let raw = raw.trim();
    let Some(row) = selected else {
        return (!raw.is_empty()).then(|| raw.to_owned());
    };
    if !row.online {
        return None;
    }
    Some(match row.source {
        Source::Local | Source::Typed | Source::Site => row.destination.clone(),
        _ => format!("{}{}", split_login(raw).0, row.destination),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(name: &str, address: &str, online: bool) -> Device {
        Device {
            name: name.into(),
            dns: format!("{name}.example.ts.net"),
            address: address.into(),
            online,
        }
    }

    #[test]
    fn local_paths_are_not_logins_or_remote_addresses() {
        let dir = std::env::temp_dir().join("photo@home");
        let name = dir.to_string_lossy();
        let rows = with_places(&Book::default(), &[], None, &name);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].source, Source::Local);
        assert_eq!(default_cursor(&rows, &name), Some(0));
        assert_eq!(resolve(rows.first(), &name).as_deref(), Some(name.as_ref()));
        assert_eq!(
            local_path("~/My files"),
            dirs::home_dir().map(|h| h.join("My files"))
        );
        for remote in [
            "studio",
            "studio:~/photos",
            "sftp://sam@studio/files",
            "~studio",
        ] {
            assert!(local_path(remote).is_none());
        }
    }

    #[test]
    fn duplicate_device_labels_require_an_explicit_choice() {
        let devices = [
            device("work", "100.64.1.1", true),
            device("work", "100.64.1.2", true),
        ];
        let rows = candidates(&[], Some(&devices), "work");
        assert_eq!(rows.len(), 3);
        assert_eq!(resolve(rows.get(1), "work").as_deref(), Some("100.64.1.2"));
        assert_eq!(resolve(rows.get(2), "work").as_deref(), Some("work"));
    }

    #[test]
    fn device_selection_preserves_the_typed_login_and_skips_offline_hosts() {
        let devices = [
            device("studio", "100.64.1.1", true),
            device("studio-2", "100.64.1.2", false),
        ];
        let rows = candidates(&[], Some(&devices), "alex@st");
        assert_eq!(default_cursor(&rows, "alex@st"), Some(0));
        assert_eq!(
            resolve(rows.first(), "alex@st").as_deref(),
            Some("alex@100.64.1.1")
        );
        assert_eq!(resolve(rows.get(1), "alex@st"), None);
        assert_eq!(resolve(rows.get(2), "alex@st").as_deref(), Some("alex@st"));
    }

    #[test]
    fn typed_addresses_pass_through_and_an_empty_field_connects_nowhere() {
        let rows = candidates(&[], None, "demo@host:2222");
        assert_eq!(rows.len(), 1);
        let at = default_cursor(&rows, "demo@host:2222").unwrap();
        assert_eq!(
            resolve(rows.get(at), "demo@host:2222").as_deref(),
            Some("demo@host:2222")
        );
        assert_eq!(default_cursor(&[], ""), None);
        assert_eq!(resolve(None, "  "), None);
    }

    #[test]
    fn names_that_start_with_the_query_come_first() {
        let host = |alias: &str| Host {
            alias: alias.into(),
            ..Default::default()
        };
        let rows = candidates(&[host("east"), host("staging"), host("studio")], None, "st");
        let names: Vec<_> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["staging", "studio", "east", "st"]);
    }

    #[test]
    fn a_configured_alias_is_not_offered_twice() {
        let hosts = [Host {
            alias: "studio".into(),
            hostname: None,
            port: None,
            user: None,
            ..Default::default()
        }];
        let rows = candidates(&hosts, None, "studio");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].source, Source::Config);
        assert_eq!(candidates(&hosts, None, "stu").len(), 2);
    }
}
