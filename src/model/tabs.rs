//! Only settled folder locations survive a restart. No half-typed address,
//! login prompt, selection or extra transfer destination is serialized.
use super::{Folders, Location, Model, Node, Place, Request, Side};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize, PartialEq, Debug)]
pub(super) struct Tabs {
    stacks: [Vec<Option<Node>>; 2],
    front: [usize; 2],
    right: bool,
}

impl Tabs {
    fn capture(folders: &Folders) -> Self {
        let mut tabs = Self {
            right: folders.active == Side::Right,
            ..Default::default()
        };
        for side in [Side::Left, Side::Right] {
            let at = side as usize;
            for tab in folders.stack(side) {
                if folders.is_front(tab.id) {
                    tabs.front[at] = tabs.stacks[at].len()
                }
                tabs.stacks[at].push(tab.node());
            }
        }
        tabs
    }

    fn install(self, folders: &mut Folders) -> Vec<(u64, Node)> {
        let mut open = Vec::new();
        for (side, stack) in [Side::Left, Side::Right].into_iter().zip(self.stacks) {
            let mut front = folders.front(side).id;
            for (position, node) in stack.into_iter().enumerate() {
                let id = if position == 0 {
                    front
                } else {
                    folders.open(side, Place::Asking)
                };
                if position == self.front[side as usize] {
                    front = id
                }
                let tab = folders.tab_mut(id).unwrap();
                tab.place = Place::Asking;
                match &node {
                    Some(Node::Local(path)) if path.is_absolute() => {
                        tab.place = Place::Here;
                        tab.folder.path = Location::Local(path.clone());
                    }
                    Some(Node::Remote(host, _))
                        if Request::parse(host).is_ok_and(|r| r.host == *host) => {}
                    _ => continue,
                }
                if let Some(node) = node {
                    open.push((id, node))
                }
            }
            folders.bring(front);
        }
        folders.active = if self.right { Side::Right } else { Side::Left };
        open
    }
}

impl Model {
    pub(super) fn restore_tabs(&mut self, tabs: Tabs) {
        for (id, node) in tabs.install(&mut self.folders) {
            match node {
                Node::Local(_) => {
                    if let Some(tab) = self.folders.tab_mut(id) {
                        tab.folder.show_hidden = self.preferences.show_hidden;
                        tab.folder.folders_first = self.preferences.folders_first;
                    }
                    self.refresh_tab(id);
                }
                Node::Remote(host, path) => {
                    self.open_request(
                        Request {
                            host: host.clone(),
                            path: Some(path),
                            ..Default::default()
                        },
                        Some(id),
                    );
                    if let Some(attempt) = self.attempts.get(&host) {
                        self.restoring.insert(attempt.id);
                    }
                }
            }
        }
    }

    pub(super) fn save_tabs(&self) {
        if self.preferences.reopen_tabs
            && !self.book.private
            && let Some(history) = &self.history
        {
            let tabs = Tabs::capture(&self.folders);
            history.save(move |pending| pending.tabs = Some(tabs));
        }
    }

    pub fn reopen_tabs(&mut self, enabled: bool) {
        self.preferences.reopen_tabs = enabled && !self.book.private;
        self.preferences.save();
        if self.preferences.reopen_tabs {
            self.save_tabs()
        } else if let Some(history) = &self.history {
            history.save(|pending| {
                pending.tabs = None;
                pending.forget_tabs = true
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip_keeps_order_and_focus_without_pending_input_or_ticks() {
        let here = Location::Local(std::env::temp_dir());
        let new = || Folders::new(here.clone(), here.clone());
        let mut before = new();
        let other = before.open(Side::Right, Place::Host("studio".into()));
        before.tab_mut(other).unwrap().folder.path = Location::Remote("/photos".into());
        let next = before.open(Side::Left, Place::Here);
        before.bring(1);
        before.tab_mut(next).unwrap().ticked = true;
        before.tab_mut(2).unwrap().ask.address = "private draft".into();
        let bytes = serde_json::to_string(&Tabs::capture(&before)).unwrap();
        assert!(!bytes.contains("private draft"));
        let mut after = new();
        let requests = serde_json::from_str::<Tabs>(&bytes)
            .unwrap()
            .install(&mut after);
        assert_eq!(after.active, Side::Left);
        assert_eq!(after.front(Side::Left).id, 1);
        assert!(after.iter().all(|tab| !tab.ticked));
        assert_eq!(requests.len(), 3);
        assert_eq!(
            requests.last(),
            Some(&(
                after.front(Side::Right).id,
                Node::Remote("studio".into(), "/photos".into())
            ))
        );
    }
}
