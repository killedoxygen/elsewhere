//! Paths as a person would say them: which machine, then the folder, with home as `~`.
use crate::{app::App, files::Location, transfer::Node};

pub struct Place {
    /// `None` is this computer.
    pub host: Option<String>,
    pub path: String,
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
