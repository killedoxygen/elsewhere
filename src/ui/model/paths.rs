//! Paths as a person would say them: which machine, then the folder, with home as `~`.
use crate::{app::App, files::Location, transfer::Node};

pub struct Place {
    /// `None` is this computer.
    pub host: Option<String>,
    pub path: String,
}

/// Keep the machine or bucket visible at narrow widths. The host menu
/// retains the full address, including the account and any custom endpoint.
pub fn host_label(book: &crate::workspace::Book, host: &str) -> String {
    use crate::destination::service::{Address, Protocol};
    if let Some(site) = book.production_site(host) {
        return format!("Live  /  {}", site.name);
    }
    if let Some(site) = book
        .sites
        .iter()
        .find(|s| crate::destination::Request::parse(&s.address).is_ok_and(|r| r.host == host))
    {
        return site.name.clone();
    }
    let Ok(a) = Address::parse(host) else {
        return host.to_owned();
    };
    if a.protocol == Protocol::S3 {
        return a.bucket;
    }
    let default = match a.protocol {
        Protocol::Ftp | Protocol::Ftps => 21,
        _ if a.cleartext => 80,
        _ => 443,
    };
    if a.port == default {
        a.hostname
    } else {
        format!("{}:{}", a.hostname, a.port)
    }
}

/// `path` with `home` written as `~`, when it lies inside it.
pub fn shorten(path: &str, home: &str) -> String {
    let home = home.trim_end_matches('/');
    if home.is_empty() {
        return path.to_owned();
    }
    match path.strip_prefix(home) {
        Some("") => "~".to_owned(),
        Some(rest) if rest.starts_with(['/', '\\']) => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

fn local(app: &App, path: &str) -> String {
    match &app.local.home {
        Location::Local(home) => shorten(path, &home.display().to_string()),
        Location::Remote(_) => path.to_owned(),
    }
}

fn remote(app: &App, host: &str, path: &str) -> String {
    // Only the connected host's home folder is known.
    match &app.remote.home {
        Location::Remote(home) if host == app.target && app.connection.is_some() => {
            shorten(path, home)
        }
        _ => path.to_owned(),
    }
}

pub fn of(app: &App, node: &Node) -> Place {
    match node {
        Node::Local(path) => Place {
            host: None,
            path: local(app, &path.display().to_string()),
        },
        Node::Remote(host, path) => Place {
            host: Some(host.clone()),
            path: remote(app, host, path),
        },
    }
}

/// Both ends of a folder pair.
pub fn of_pair(app: &App, pair: &crate::workspace::Pair) -> (Place, Place) {
    (
        Place {
            host: None,
            path: local(app, &pair.local.display().to_string()),
        },
        Place {
            host: Some(pair.host.clone()),
            path: remote(app, &pair.host, &pair.remote),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::shorten;

    #[test]
    fn home_becomes_a_tilde_only_at_a_folder_boundary() {
        assert_eq!(shorten("/home/demo", "/home/demo"), "~");
        assert_eq!(
            shorten("/home/demo/sites/atlas", "/home/demo/"),
            "~/sites/atlas"
        );
        assert_eq!(
            shorten("/home/demolition", "/home/demo"),
            "/home/demolition"
        );
        assert_eq!(shorten("/var/www", "/home/demo"), "/var/www");
    }
}
