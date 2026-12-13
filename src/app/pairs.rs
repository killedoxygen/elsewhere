use super::*;

impl App {
    pub fn pair(&self) -> Option<Pair> {
        self.connection.as_ref()?;
        let Location::Local(local) = &self.local.path else {
            return None;
        };
        let remote = self.remote.path.label();
        Some(Pair {
            name: remote
                .rsplit('/')
                .find(|s| !s.is_empty())
                .unwrap_or(&self.target)
                .into(),
            local: local.clone(),
            host: self.target.clone(),
            remote,
        })
    }

    pub fn remember(&mut self) {
        if self.local.loading || self.remote.loading {
            return;
        }
        if let Some(pair) = self.pair() {
            self.visited.insert(pair.host.clone(), pair.clone());
            if !self.book.private && self.book.recent.first() != Some(&pair) {
                self.book.remember(pair);
                self.save_book();
            }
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
            self.notice("Folder pair saved. Linked browsing is on.");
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
            self.notice("Folders unlinked.")
        } else {
            self.linked = self.pair();
            self.notice("Browsing together. Only matching folders will open.");
        }
    }
    pub(super) fn follow(&mut self, side: Side) {
        let Some(link) = &self.linked else { return };
        if link.host != self.target {
            return;
        }
        let other = if side == Side::Local {
            Side::Remote
        } else {
            Side::Local
        };
        if let Some(path) = link.matching(side, &self.pane(side).path) {
            if self.pane(other).path != path {
                self.list(other, Nav::Go, path, false);
            }
        } else {
            self.linked = None;
            self.notice("Left the folder pair. Browsing independently.");
        }
    }
}
