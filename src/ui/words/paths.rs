//! Paths as a person would say them: which machine, then the folder, with home as `~`.
use crate::model::Model;
use engine::transfer::Node;
use explorer::Location;

pub struct Place {
    /// `None` is this computer.
    pub host: Option<String>,
    pub path: String,
}

/// Keep the machine or bucket visible at narrow widths. The host menu
/// retains the full address, including the account and any custom endpoint.
pub fn host_label(book: &engine::book::Book, host: &str) -> String {
    use engine::address::service::{Address, Protocol};
    if let Some(site) = book.production_site(host) {
        return format!("Live  {}", site.name);
    }
    if let Some(site) = book
        .sites
        .iter()
        .find(|s| engine::address::Request::parse(&s.address).is_ok_and(|r| r.host == host))
    {
        return site.name.clone();
    }
    if let Some(name) = crate::model::catalog::tailnet_name(host) {
        return name.to_owned();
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

/// A path on this computer, with the user's home written as `~`.
pub fn local(path: &str) -> String {
    match dirs::home_dir() {
        Some(home) => shorten(path, &home.display().to_string()),
        None => path.to_owned(),
    }
}

fn remote(app: &Model, host: &str, path: &str) -> String {
    // A host's home is known once one of its folders has been open.
    match app.folders.on_host(host).next().map(|tab| &tab.folder.home) {
        Some(Location::Remote(home)) => shorten(path, home),
        _ => path.to_owned(),
    }
}

pub fn of(app: &Model, node: &Node) -> Place {
    match node {
        Node::Local(path) => Place {
            host: None,
            path: local(&path.display().to_string()),
        },
        Node::Remote(host, path) => Place {
            host: Some(host.clone()),
            path: remote(app, host, path),
        },
    }
}

/// Both ends of a folder pair.
pub fn of_pair(app: &Model, pair: &engine::book::Pair) -> (Place, Place) {
    (
        Place {
            host: None,
            path: local(&pair.local.display().to_string()),
        },
        Place {
            host: Some(pair.host.clone()),
            path: remote(app, &pair.host, &pair.remote),
        },
    )
}

/// A folder as a few words: `~/sites/atlas on studio`, or just the path when it is here.
pub fn sentence(app: &Model, node: &Node) -> String {
    let place = of(app, node);
    let path = if place.path == "~" {
        "Home".to_owned()
    } else {
        place.path
    };
    match place.host {
        Some(host) => format!("{path} on {}", host_label(&app.book, &host)),
        None => path,
    }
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
