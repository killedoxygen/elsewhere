//! Only settled folder locations survive a restart. No half-typed address,
//! login prompt, selection or extra transfer destination is serialized.
use super::{Folders, Location, Model, Node, PaneId, Place, Request, Tile};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, PartialEq, Debug)]
pub(super) struct Tabs {
    tree: Tile,
    stacks: BTreeMap<usize, SavedStack>,
    active: PaneId,
    previous: Option<PaneId>,
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct SavedStack {
    locations: Vec<Option<Node>>,
    front: usize,
}

impl Default for Tabs {
    fn default() -> Self {
        Self {
            tree: Tile::Pane(PaneId::FIRST),
            stacks: BTreeMap::from([(
                0,
                SavedStack {
                    locations: vec![],
                    front: 0,
                },
            )]),
            active: PaneId::FIRST,
            previous: None,
        }
    }
}
impl Tabs {
    /// Import the two columns from the original opt-in session file once.
    /// No connection is attempted until the resulting tree passes validation.
    pub(super) fn read(path: &std::path::Path) -> anyhow::Result<Option<Self>> {
        let Some(value) = super::store::read::<Option<serde_json::Value>>(path)? else {
            return Ok(None);
        };
        if !value.get("stacks").is_some_and(serde_json::Value::is_array) {
            return Ok(Some(serde_json::from_value(value)?));
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Columns {
            stacks: [Vec<Option<Node>>; 2],
            front: [usize; 2],
            right: bool,
        }
        let Columns {
            stacks,
            front,
            right,
        } = serde_json::from_value(value)?;
        let mut tree = Tile::Pane(PaneId::FIRST);
        tree.split(PaneId::FIRST, PaneId::SECOND, super::Direction::Right);
        Ok(Some(Self {
            tree,
            stacks: stacks
                .into_iter()
                .zip(front)
                .enumerate()
                .map(|(i, (locations, front))| (i, SavedStack { locations, front }))
                .collect(),
            active: PaneId(usize::from(right)),
            previous: Some(PaneId(usize::from(!right))),
        }))
    }

    fn capture(folders: &Folders) -> Self {
        let stacks = folders
            .fronts()
            .map(|(pane, tab)| {
                let front = folders
                    .stack(pane)
                    .position(|t| t.id == tab.id)
                    .unwrap_or_default();
                let locations = folders.stack(pane).map(|t| t.node()).collect();
                (pane.0, SavedStack { locations, front })
            })
            .collect();
        Self {
            tree: folders.tree.clone(),
            stacks,
            active: folders.active,
            previous: folders.previous,
        }
    }

    fn install(self, folders: &mut Folders) -> Vec<(u64, Node)> {
        let mut open = Vec::new();
        let panes = self.tree.panes();
        if panes.len() != self.stacks.len()
            || !panes.contains(&self.active)
            || panes.iter().collect::<std::collections::HashSet<_>>().len() != panes.len()
            || panes.iter().any(|id| {
                id.0 > usize::MAX / 2
                    || self.stacks.get(&id.0).is_none_or(|s| {
                        (s.locations.is_empty() && panes.len() > 1)
                            || s.front >= s.locations.len().max(1)
                    })
            })
        {
            return folders
                .iter()
                .filter_map(|tab| Some((tab.id, tab.node()?)))
                .collect();
        }
        folders.restore_layout(self.tree);
        for (pane, stack) in self.stacks {
            let mut selected = None;
            for (position, node) in stack.locations.into_iter().enumerate() {
                // Open local tabs with the same Home as a fresh window so
                // the Home label and ~/ paths work after a restart too.
                let place = match &node {
                    Some(Node::Local(path)) if path.is_absolute() => Place::Here,
                    _ => Place::Asking,
                };
                let id = folders.open(PaneId(pane), place);
                if position == stack.front {
                    selected = Some(id)
                }
                let tab = folders.tab_mut(id).unwrap();
                match &node {
                    Some(Node::Local(path)) if tab.is_here() => {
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
            if let Some(id) = selected {
                folders.bring(id)
            }
        }
        folders.active = self.active;
        folders.previous = self
            .previous
            .filter(|p| *p != self.active && panes.contains(p))
            .or_else(|| panes.into_iter().find(|p| *p != self.active));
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
                    self.open_request(Request::new(&host, Some(path)), Some(id));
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
    fn a_single_local_tab_keeps_its_home_on_restore() {
        let dir = tempfile::tempdir().unwrap();
        let home = Location::Local(dir.path().into());
        let here = home.child("Documents");
        let before = Folders::new(home.clone(), here.clone());
        let mut after = Folders::new(home.clone(), home.clone());
        Tabs::capture(&before).install(&mut after);
        assert_eq!(after.panes(), [PaneId::FIRST]);
        assert_eq!(after.other(after.active), None);
        let tab = after.front(after.active);
        assert_eq!(tab.folder.home, home);
        assert_eq!(tab.folder.path, here);
    }

    #[test]
    fn round_trip_keeps_order_and_focus_without_pending_input_or_ticks() {
        let here = Location::Local(std::env::temp_dir());
        let new = || Folders::new(here.clone(), here.clone());
        let mut before = new();
        before.split(PaneId::FIRST, super::super::Axis::Columns);
        let other = before.open(PaneId::SECOND, Place::Host("studio".into()));
        before.tab_mut(other).unwrap().folder.path = Location::Remote("/photos".into());
        let next = before.open(PaneId::FIRST, Place::Here);
        before.bring(1);
        before.tab_mut(next).unwrap().ticked = true;
        before.tab_mut(2).unwrap().ask.address = "private draft".into();
        let bytes = serde_json::to_string(&Tabs::capture(&before)).unwrap();
        assert!(!bytes.contains("private draft"));
        let mut after = new();
        let requests = serde_json::from_str::<Tabs>(&bytes)
            .unwrap()
            .install(&mut after);
        assert_eq!(after.active, PaneId::FIRST);
        assert_eq!(after.front(PaneId::FIRST).id, 1);
        assert!(after.iter().all(|tab| !tab.ticked));
        assert_eq!(requests.len(), 3);
        assert_eq!(
            requests.last(),
            Some(&(
                after.front(PaneId::SECOND).id,
                Node::Remote("studio".into(), "/photos".into())
            ))
        );
    }

    #[test]
    fn importing_a_saved_pair_keeps_both_tab_stacks_and_focus() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("tabs.json");
        let here = Location::Local(dir.path().into());
        let mut f = Folders::new(here.clone(), here.clone());
        let first = f.front(PaneId::FIRST).node().unwrap();
        let old = serde_json::json!({"stacks":[[first,null],[null]],"front":[1,0],"right":true});
        super::super::store::write(&file, &old).unwrap();
        let opens = Tabs::read(&file).unwrap().unwrap().install(&mut f);
        assert_eq!(opens, [(1, first)]);
        assert_eq!(f.active, PaneId::SECOND);
        assert_eq!(f.front(PaneId::FIRST).id, 2);
        let saved = Tabs::capture(&f);
        super::super::store::write(&file, &saved).unwrap();
        assert_eq!(Tabs::read(&file).unwrap().unwrap(), saved);
    }

    #[test]
    fn nested_splits_and_closed_workspaces_round_trip() {
        let here = Location::Local(std::env::temp_dir());
        let new = || Folders::new(here.clone(), here.clone());
        let mut before = new();
        before.split(PaneId::FIRST, super::super::Axis::Columns);
        let bottom = before.split(PaneId::SECOND, super::super::Axis::Rows);
        before.tree.rotate(PaneId::FIRST);
        before.open(bottom, Place::Here);
        before.focus(PaneId::FIRST);
        for empty in [false, true] {
            if empty {
                while !before.empty() {
                    before.close(before.front(before.active).id);
                }
            }
            let mut after = new();
            let state = Tabs::capture(&before);
            let bytes = serde_json::to_string(&state).unwrap();
            serde_json::from_str::<Tabs>(&bytes)
                .unwrap()
                .install(&mut after);
            assert_eq!(Tabs::capture(&after), state);
        }
    }
}
