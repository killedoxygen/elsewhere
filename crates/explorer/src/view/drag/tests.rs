use super::{
    Context, Dragged, Dropped, Folder, Host, Intent, Key, Kind, Location, Look, Pickup, Window,
};
use crate::view::State;
use crate::{
    Entry,
    folder::{Mode, Nav},
};
use gpui::Modifiers;

#[test]
fn only_shift_alone_requests_a_move() {
    assert!(super::move_requested(Modifiers::shift()));
    for modifiers in [
        Modifiers::default(),
        Modifiers::alt(),
        Modifiers::control(),
        Modifiers::control_shift(),
        Modifiers::command_shift(),
    ] {
        assert!(!super::move_requested(modifiers));
    }
}

struct Listing(Folder);
impl Host for Listing {
    fn folder(&self, _: Key) -> Option<&Folder> {
        Some(&self.0)
    }
    fn state(&self, _: Key) -> &State {
        unreachable!()
    }
    fn look(&self, _: Key) -> Look {
        unreachable!()
    }
    fn act(&mut self, _: Key, _: Intent, _: &mut Window, _: &mut Context<Self>) {
        unreachable!()
    }
}

fn drag(root: Location, items: Vec<(Location, Kind)>) -> Dragged {
    let drag = Dragged::new(1.into(), 1);
    drag.files.replace(Some(Dropped::Rows {
        from: 1,
        root,
        items,
    }));
    drag
}

#[test]
fn native_paths_preserve_the_pickup_and_leave_rows_for_reentry() {
    let base = std::env::current_dir().unwrap();
    let root = Location::Local(base.clone());
    let mut folder = Folder::new(root.clone());
    folder.loaded(
        Nav::Refresh,
        root.clone(),
        vec![
            Entry::new("src", Kind::Folder),
            Entry::new("a #1.txt", Kind::File),
        ],
    );
    folder.set_mode(Mode::Tree);
    folder.unfold(0, true);
    folder.wanted();
    folder.supply(root.child("src"), Ok(vec![Entry::new("child", Kind::File)]));
    folder.select(1, false, false);
    assert!(Pickup::Selection(1).outside_root(&folder));
    folder.select_all();
    assert!(!Pickup::Selection(1).outside_root(&folder));
    assert_eq!(folder.selected.len(), 3);
    let picked = drag(root.clone(), Pickup::Selection(1).items(&folder));
    folder.loaded(Nav::Refresh, root, vec![Entry::new("other", Kind::File)]);
    let mut host = Listing(folder);
    let super::Outgoing::Ready(paths) = picked.paths(&mut host).unwrap() else {
        panic!()
    };
    assert_eq!(
        paths.entries(),
        &[(base.join("src"), true), (base.join("a #1.txt"), false)]
    );
    assert!(matches!(picked.files.take(), Some(Dropped::Rows { items, .. }) if items.len() == 2));
    assert!(picked.paths(&mut host).is_none());
}

#[test]
fn native_drag_never_offers_a_partial_or_unprepared_selection() {
    let local = Location::Local(std::env::current_dir().unwrap());
    let remote = Location::Remote("/srv".into());
    let mut host = Listing(Folder::new(local.clone()));
    let mut items = Pickup::Single(local.child("file"), Kind::File).items(&host.0);
    assert!(
        drag(local.clone(), items.clone())
            .paths(&mut host)
            .is_some()
    );
    items.push((remote.child("file"), Kind::File));
    assert!(drag(local.clone(), items).paths(&mut host).is_none());
    assert!(drag(local, vec![]).paths(&mut host).is_none());
    let mut host = Listing(Folder::new(remote.clone()));
    let items = Pickup::Single(remote.child("file"), Kind::File).items(&host.0);
    assert!(drag(remote, items).paths(&mut host).is_none());
}
