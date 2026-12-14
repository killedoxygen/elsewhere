//! What the user asked to keep: sites, folder pairs, recent places.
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
    pub recent: Vec<Pair>,
    pub private: bool,
    pub editor: Option<String>,
}

impl Book {
    /// Apply changes since this window's last save to the latest shared copy.
    pub fn merge(&mut self, previous: &Self, next: &Self, clear: bool) {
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
                self.sites.retain(|s| s.id != site.id);
                self.sites.insert(0, site.clone());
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
        if self.private || clear {
            self.recent.clear();
        }
        if !self.private && next.recent != previous.recent {
            let changed = next
                .recent
                .iter()
                .position(|p| Some(p) == previous.recent.first())
                .unwrap_or(next.recent.len());
            for pair in next.recent[..changed].iter().rev() {
                self.remember(pair.clone());
            }
        }
    }

    /// Keep the place a host was last left at. One per host: walking through its folders
    /// moves that one place along instead of pushing the other hosts out of the list.
    pub fn remember(&mut self, where_to: Pair) {
        if self.private {
            return;
        }
        self.recent.retain(|p| p.host != where_to.host);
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
        assert_eq!(pair.matching(&remote("/sites/a/b")), Some(local.clone()));
        assert_eq!(pair.matching(&local), Some(remote("/sites/a/b")));
        for other in ["/sites2", "/sites/../tmp", "/sites/./a"] {
            assert_eq!(pair.matching(&remote(other)), None);
        }
        let mut book = Book::default();
        book.remember(pair.clone());
        book.remember(pair.clone());
        book.pin(pair);
        assert_eq!(book.recent.len(), 1);
    }

    #[test]
    fn walking_through_a_host_keeps_one_recent_place_for_it() {
        let at = |host: &str, remote: &str| Pair {
            name: String::new(),
            local: "local".into(),
            host: host.into(),
            remote: remote.into(),
        };
        let mut book = Book::default();
        book.remember(at("archive", "/2026"));
        for folder in ["/sites", "/sites/atlas", "/sites/atlas/public"] {
            book.remember(at("studio", folder));
        }
        // The host walked through last is first, where it was left; the other is kept.
        let places: Vec<_> = book
            .recent
            .iter()
            .map(|pair| (pair.host.as_str(), pair.remote.as_str()))
            .collect();
        assert_eq!(
            places,
            [("studio", "/sites/atlas/public"), ("archive", "/2026")]
        );
        book.private = true;
        book.remember(at("staging", "/"));
        assert_eq!(book.recent.len(), 2);
    }
}
