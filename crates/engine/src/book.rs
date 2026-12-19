//! What the user asked to keep: sites and folder pairs.
pub mod sites;
use crate::address::Request;
use explorer::Location;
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
        crate::address::service::format_address(&self.host, &self.remote)
    }
    pub fn same(&self, other: &Self) -> bool {
        self.local == other.local && self.host == other.host && self.remote == other.remote
    }
    /// The folder at the other end of the pair that corresponds to `path` at this end.
    pub fn matching(&self, path: &Location) -> Option<Location> {
        match path {
            Location::Local(p) => {
                let relative = p.strip_prefix(&self.local).ok()?;
                let mut other = Location::Remote(self.remote.clone());
                for part in relative.components() {
                    other = other.child(part.as_os_str().to_str()?);
                }
                Some(other)
            }
            Location::Remote(p) => {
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
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub sites: Vec<sites::Site>,
    pub pairs: Vec<Pair>,
    pub private: bool,
    pub editor: Option<String>,
}

impl Book {
    fn replace_site(&mut self, site: sites::Site) {
        self.sites.retain(|s| s.id != site.id);
        self.sites.insert(0, site);
    }

    /// Apply changes since this window's last save to the latest shared copy.
    pub fn merge(&mut self, previous: &Self, next: &Self) {
        if next.sites != previous.sites {
            self.sites.retain(|s| {
                !previous.sites.iter().any(|old| old.id == s.id)
                    || next.sites.iter().any(|new| new.id == s.id)
            });
            for site in next
                .sites
                .iter()
                .rev()
                .filter(|s| !previous.sites.contains(s))
            {
                self.replace_site(site.clone());
            }
        }
        if next.editor != previous.editor {
            self.editor.clone_from(&next.editor);
        }
        if next.private != previous.private {
            self.private = next.private;
        }
        if next.pairs != previous.pairs {
            for removed in previous
                .pairs
                .iter()
                .filter(|p| !next.pairs.iter().any(|q| p.same(q)))
            {
                self.pairs.retain(|pair| !pair.same(removed));
            }
            for pair in next
                .pairs
                .iter()
                .rev()
                .filter(|p| !previous.pairs.contains(p))
            {
                self.pin(pair.clone());
            }
        }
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
        assert_eq!(pair.matching(&remote("/sites/a/b")), Some(local.clone()));
        assert_eq!(pair.matching(&local), Some(remote("/sites/a/b")));
        for other in ["/sites2", "/sites/../tmp", "/sites/./a"] {
            assert_eq!(pair.matching(&remote(other)), None);
        }
        let mut book = Book::default();
        book.pin(pair.clone());
        book.pin(pair);
        assert_eq!(book.pairs.len(), 1);
    }

    #[test]
    fn legacy_recents_are_ignored_and_dropped_on_save() {
        let pair =
            serde_json::json!({"local":"here", "host":"studio", "remote":"/", "name":"work"});
        let data = serde_json::json!({"recent": [pair], "pairs": [pair]});
        let book: Book = serde_json::from_value(data).unwrap();
        assert_eq!(book.pairs[0].host, "studio");
        assert!(serde_json::to_value(book).unwrap().get("recent").is_none());
    }
}
