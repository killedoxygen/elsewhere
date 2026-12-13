use crate::{destination::Request, files::Location, pane::Side};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pair {
    pub name: String,
    pub local: PathBuf,
    pub host: String,
    pub remote: String,
}

impl Pair {
    pub fn route(&self, linked: bool) -> Request {
        Request {
            host: self.host.clone(),
            path: Some(self.remote.clone()),
            local: Some(self.local.clone()),
            linked,
        }
    }
    pub fn label(&self) -> String {
        format!("{}:{}", self.host, self.remote)
    }
    pub fn same(&self, other: &Self) -> bool {
        self.local == other.local && self.host == other.host && self.remote == other.remote
    }
    pub fn matching(&self, side: Side, path: &Location) -> Option<Location> {
        match (side, path) {
            (Side::Local, Location::Local(p)) => {
                let relative = p.strip_prefix(&self.local).ok()?;
                let mut other = Location::Remote(self.remote.clone());
                for part in relative.components() {
                    other = other.child(part.as_os_str().to_str()?);
                }
                Some(other)
            }
            (Side::Remote, Location::Remote(p)) => {
                if p == &self.remote {
                    return Some(Location::Local(self.local.clone()));
                }
                let relative = p
                    .strip_prefix(self.remote.trim_end_matches('/'))?
                    .strip_prefix('/')?;
                let mut other = Location::Local(self.local.clone());
                for name in relative.split('/') {
                    other.validate_child(name).ok()?;
                    other = other.child(name);
                }
                Some(other)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub pairs: Vec<Pair>,
    pub recent: Vec<Pair>,
    pub private: bool,
    pub editor: Option<String>,
}

impl Book {
    pub fn remember(&mut self, where_to: Pair) {
        if self.private {
            return;
        }
        self.recent
            .retain(|p| p.host != where_to.host || p.remote != where_to.remote);
        self.recent.insert(0, where_to);
        self.recent.truncate(12);
    }
    pub fn pin(&mut self, pair: Pair) {
        self.pairs.retain(|p| !p.same(&pair));
        self.pairs.insert(0, pair);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pair_mapping_has_folder_boundaries() {
        let pair = Pair {
            name: "Atlas".into(),
            local: "local".into(),
            host: "studio".into(),
            remote: "/sites".into(),
        };
        let remote = |value: &str| Location::Remote(value.to_owned());
        let local = Location::Local(PathBuf::from("local").join("a").join("b"));
        assert_eq!(
            pair.matching(Side::Remote, &remote("/sites/a/b")),
            Some(local.clone())
        );
        assert_eq!(
            pair.matching(Side::Local, &local),
            Some(remote("/sites/a/b"))
        );
        for other in ["/sites2", "/sites/../tmp", "/sites/./a"] {
            assert_eq!(pair.matching(Side::Remote, &remote(other)), None);
        }
        let mut book = Book::default();
        book.remember(pair.clone());
        book.remember(pair.clone());
        book.pin(pair);
        assert_eq!(book.recent.len(), 1);
    }
}
