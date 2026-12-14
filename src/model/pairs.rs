//! A pair is a folder here and a folder on a host that belong together. It can be saved
//! by name, and the two can be browsed as one.
use super::*;

impl Model {
    /// The two folders in front, when one is here and the other on a host.
    pub fn pair(&self) -> Option<Pair> {
        let tabs = self.folders.pair().map(|side| self.folders.front(side));
        let (here, there) = match tabs {
            [a, b] if a.is_here() && b.host().is_some() => (a, b),
            [a, b] if b.is_here() && a.host().is_some() => (b, a),
            _ => return None,
        };
        let host = there.host()?;
        self.pool.get(host)?;
        let Location::Local(local) = &here.folder.path else {
            return None;
        };
        let remote = there.folder.path.label();
        Some(Pair {
            name: remote
                .rsplit('/')
                .find(|s| !s.is_empty())
                .unwrap_or(host)
                .into(),
            local: local.clone(),
            host: host.to_owned(),
            remote,
        })
    }

    pub(super) fn remember(&mut self) {
        if self
            .folders
            .pair()
            .iter()
            .any(|&side| self.pane(side).loading)
        {
            return;
        }
        if let Some(pair) = self.pair()
            && !self.book.private
            && self.book.recent.first() != Some(&pair)
        {
            self.book.remember(pair);
            self.save_book();
        }
    }

    pub fn save_book(&self) {
        if let Some(history) = &self.history {
            history.save(|pending| pending.book = Some(self.book.clone()));
        }
    }

    pub fn pin(&mut self, name: String) {
        if let Some(mut pair) = self.pair() {
            if !name.trim().is_empty() {
                pair.name = name.trim().to_owned();
            }
            self.book.pin(pair.clone());
            self.linked = Some(pair);
            self.save_book();
            self.notice("Pair saved. The two folders are browsed together.");
        }
    }

    pub fn forget(&mut self, pair: Pair) {
        self.book.pairs.retain(|p| !p.same(&pair));
        if self.linked.as_ref().is_some_and(|p| p.same(&pair)) {
            self.linked = None;
        }
        self.save_book();
    }

    pub fn toggle_link(&mut self) {
        if self.linked.take().is_some() {
            self.notice("The folders are browsed on their own again.")
        } else if let Some(pair) = self.pair() {
            self.linked = Some(pair);
            self.notice("Browsing together. Only matching folders will open.");
        } else {
            self.notice("Browsing together needs a folder here and one on a host.");
        }
    }

    /// One folder of a linked pair went somewhere: take the other to the matching place.
    pub(super) fn follow(&mut self, moved: TabId) {
        let Some(link) = &self.linked else { return };
        let Some(side) = self.folders.side_of(moved) else {
            return;
        };
        if !self.folders.is_front(moved) {
            return;
        }
        let Some(peer) = self.folders.other(side) else {
            return;
        };
        let other = self.folders.front(peer);
        let tab = self.folders.front(side);
        // The pair is the two folders in front: one here, one on the pair's host.
        let hosts = [tab.host(), other.host()];
        if !hosts.contains(&Some(link.host.as_str())) || !(tab.is_here() || other.is_here()) {
            return;
        }
        if let Some(path) = link.matching(&tab.folder.path) {
            if other.folder.path != path {
                let id = other.id;
                self.list(id, Nav::Go, path, false);
            }
        } else {
            self.linked = None;
            self.notice("Left the pair. The folders are browsed on their own.");
        }
    }
}
