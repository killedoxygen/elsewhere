use super::*;

fn split_folders() -> Folders {
    let home = Location::Local("/home/sam".into());
    let mut f = Folders::new(home.clone(), home);
    f.split(PaneId::FIRST, Axis::Columns);
    f.focus(PaneId::FIRST);
    f
}

#[test]
fn a_local_launch_has_one_focused_folder_and_no_peer() {
    let home = Location::Local("/home/sam".into());
    for path in [home.clone(), Location::Local("/photos".into())] {
        let f = Folders::new(home.clone(), path.clone());
        assert_eq!(f.panes(), [PaneId::FIRST]);
        assert_eq!(f.count(f.active), 1);
        assert_eq!(f.other(f.active), None);
        let tab = f.front(f.active);
        assert!(tab.is_here());
        assert_eq!(tab.folder.path, path);
        assert_eq!(tab.folder.home, home);
    }
}

#[test]
fn losing_a_drive_clears_its_background_transfer_target_and_history() {
    let mut model = crate::model::Model::for_test();
    let side = model.folders.active;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("usb");
    let photos = Location::Local(root.join("photos"));
    let other = Location::Local(dir.path().join("usb-backup"));
    let home = Location::Local(dir.path().to_owned());
    let first = model.folders.front(side).id;
    model.pane_mut(side).home = home.clone();
    model.pane_mut(side).path = photos.clone();
    model.folders.open(side, Place::Here);
    model.folders.tab_mut(first).unwrap().ticked = true;
    model.pane_mut(side).path = other.clone();
    model.pane_mut(side).back = vec![home.clone(), photos];
    model.volume_removed(&root);
    let tab = model.folders.tab(first).unwrap();
    assert!(!tab.ticked);
    assert_eq!(tab.folder.path, home);
    assert_eq!(model.pane(side).path, other);
    assert_eq!(model.pane(side).back, [home]);
}

#[test]
fn a_new_tab_stands_after_the_front_one_and_comes_forward() {
    let mut f = split_folders();
    let downloads = f.open(PaneId::FIRST, Place::Here);
    let order: Vec<_> = f.stack(PaneId::FIRST).map(|t| t.id).collect();
    assert_eq!(order, [1, downloads]);
    assert_eq!(f.front(PaneId::FIRST).id, downloads);
    f.bring(1);
    let between = f.open(PaneId::FIRST, Place::Here);
    let order: Vec<_> = f.stack(PaneId::FIRST).map(|t| t.id).collect();
    assert_eq!(order, [1, between, downloads]);
}

#[test]
fn close_collapses_the_split_and_then_leaves_no_tabs() {
    let mut f = split_folders();
    f.close(2);
    assert_eq!(f.panes(), [PaneId::FIRST]);
    assert!(f.targets(PaneId::FIRST).is_empty());
    f.close(1);
    assert!(f.empty());
    assert_eq!(f.count(f.active), 0);
    assert_eq!(f.front(f.active).id, 0);
    let id = f.open(f.active, Place::Here);
    assert_eq!(f.front(f.active).id, id);
}

#[test]
fn nested_tiles_preserve_identity_across_move_and_join() {
    let mut f = split_folders();
    let lower = f.split(PaneId::FIRST, Axis::Rows);
    let tab = f.front(lower).id;
    assert_eq!(f.panes(), [PaneId::FIRST, lower, PaneId::SECOND]);
    f.focus(PaneId::SECOND);
    assert_eq!(f.other(f.active), Some(lower));
    f.move_to(2, lower);
    assert_eq!(f.panes(), [PaneId::FIRST, lower]);
    f.bring(tab);
    f.join();
    assert_eq!(f.panes(), [lower]);
    assert_eq!(f.front(lower).id, tab);
    assert_eq!(f.count(lower), 3);
    assert_eq!(f.other(lower), None);
}

#[test]
fn ticked_tabs_behind_receive_too_and_the_front_one_always_does() {
    let mut f = split_folders();
    let staging = f.open(PaneId::SECOND, Place::Host("staging".into()));
    let archive = f.open(PaneId::SECOND, Place::Host("archive".into()));
    f.tab_mut(staging).unwrap().ticked = true;
    let to: Vec<_> = f.targets(PaneId::FIRST).iter().map(|t| t.id).collect();
    assert_eq!(to, [staging, archive]);
    // Coming forward clears the tick: it would say the same thing twice.
    f.bring(staging);
    assert!(!f.front(PaneId::SECOND).ticked);
    let to: Vec<_> = f.targets(PaneId::FIRST).iter().map(|t| t.id).collect();
    assert_eq!(to, [staging]);
}

#[test]
fn a_transfer_never_targets_itself_or_the_same_destination_twice() {
    let mut f = split_folders();
    let other = f.open(PaneId::SECOND, Place::Here);
    f.tab_mut(other).unwrap().folder.path = f.front(PaneId::FIRST).folder.path.clone();
    assert!(f.targets(PaneId::FIRST).is_empty());
    let a = f.open(PaneId::SECOND, Place::Host("studio".into()));
    let b = f.open(PaneId::SECOND, Place::Host("studio".into()));
    f.tab_mut(a).unwrap().ticked = true;
    assert_eq!(f.targets(PaneId::FIRST).len(), 1);
    f.tab_mut(b).unwrap().folder.path = Location::Remote("/other".into());
    assert_eq!(f.targets(PaneId::FIRST).len(), 2);
}

#[test]
fn a_tab_crosses_the_seam_or_the_sides_trade_places() {
    let mut f = split_folders();
    let second = f.open(PaneId::FIRST, Place::Here);
    f.cross(second);
    assert_eq!(f.side_of(second), Some(PaneId::SECOND));
    assert_eq!(f.front(PaneId::SECOND).id, second);
    assert_eq!(f.front(PaneId::FIRST).id, 1);
    // The last tab of a side cannot leave it bare.
    f.cross(1);
    assert_eq!(f.panes(), [PaneId::SECOND, PaneId::FIRST]);
    assert_eq!(f.count(PaneId::SECOND), 2);
}

#[test]
fn closing_the_last_created_pane_never_recycles_its_id() {
    let mut f = split_folders();
    let closed = f.split(f.active, Axis::Rows);
    f.close(f.front(closed).id);
    let next = f.split(f.active, Axis::Rows);
    assert_ne!(closed, next);
    f.focus(closed);
    assert_eq!(f.active, next);
}

#[test]
fn moving_an_existing_tab_to_a_split_preserves_its_draft() {
    let mut f = split_folders();
    let draft = f.open(f.active, Place::Asking);
    f.tab_mut(draft).unwrap().ask.address = "work".into();
    f.split_off(draft, Axis::Rows);
    assert_eq!(f.front(f.active).id, draft);
    assert_eq!(f.front(f.active).ask.address, "work");
    assert_eq!(f.front(PaneId::FIRST).id, 1);
    assert_eq!(f.pane_count(), 3);
    f.split_off(draft, Axis::Columns);
    assert_eq!(f.pane_count(), 3);
    f.join();
    assert_eq!(f.count(f.active), 3);
    assert_eq!(f.front(f.active).id, draft);
}

#[test]
fn resizing_and_rotating_an_inner_divider_leaves_its_parent_untouched() {
    let mut f = split_folders();
    let lower = f.split(PaneId::SECOND, Axis::Rows);
    let Tile::Split { fraction, .. } = f.tree.boundary(lower).unwrap() else {
        panic!()
    };
    *fraction = 0.7;
    assert!(f.tree.rotate(lower));
    let Tile::Split {
        axis: Axis::Columns,
        fraction,
        children,
    } = &f.tree
    else {
        panic!()
    };
    assert_eq!(*fraction, 0.5);
    assert!(matches!(
        children[1],
        Tile::Split {
            axis: Axis::Columns,
            fraction: 0.7,
            ..
        }
    ));
    f.tree.balance();
    assert!(matches!(
        f.tree.boundary(lower),
        Some(Tile::Split { fraction: 0.5, .. })
    ));
    f.close(f.front(lower).id);
    assert_eq!(f.active, PaneId::SECOND);
    assert_eq!(f.pair(), [PaneId::FIRST, PaneId::SECOND]);
}

#[test]
fn projecting_a_split_does_not_change_focus_tabs_or_transfer_targets() {
    let mut f = split_folders();
    let source = PaneId::SECOND;
    let a = f.open(source, Place::Host("archive".into()));
    let b = f.open(source, Place::Host("studio".into()));
    f.tab_mut(a).unwrap().ticked = true;
    let original = f.tree.clone();
    let (preview, slot) = f.preview_split(source, Direction::Left);
    assert_eq!(f.tree, original);
    assert_eq!(f.active, source);
    assert_eq!(f.front(source).id, b);
    assert_eq!(f.count(source), 3);
    assert_eq!(f.targets(PaneId::FIRST).len(), 2);

    let new = f.place(source, source, Direction::Left);
    assert_eq!(f.tree, preview);
    assert_eq!(slot, new);
    assert_eq!(f.panes(), [PaneId::FIRST, new, source]);
    assert_eq!(f.active, new);
    assert_eq!(f.other(new), Some(source));
    assert_eq!(
        f.targets(new).iter().map(|t| t.id).collect::<Vec<_>>(),
        [a, b]
    );
    f.close(f.front(new).id);
    assert_eq!(f.tree, original);
    assert_eq!(f.front(source).id, b);
}

#[test]
fn the_first_tab_fills_the_window_and_preserves_input() {
    let mut f = split_folders();
    f.close(2);
    f.close(1);
    let source = f.active;
    f.front_mut(source).ask.address = "unfinished".into();
    let (tree, target) = f.preview_split(source, Direction::Up);
    assert_eq!(tree, Tile::Pane(source));
    assert_eq!(f.split(source, Axis::Rows), target);
    assert_eq!(f.panes(), [source]);
    assert_eq!(f.count(source), 1);
    assert_eq!(f.front(source).ask.address, "unfinished");
}

#[test]
fn placement_always_adds_one_tab_and_leaves_every_pane_occupied() {
    let mut f = split_folders();
    let original = f.tree.clone();
    for edge in [
        Direction::Left,
        Direction::Down,
        Direction::Right,
        Direction::Up,
    ] {
        let before = f.iter().count();
        let target = f.place(PaneId::FIRST, PaneId::SECOND, edge);
        assert_eq!(f.other(target), Some(PaneId::FIRST));
        assert_eq!(f.iter().count(), before + 1);
        assert_eq!(f.pane_count(), 3);
        for id in f.panes() {
            assert_eq!(f.count(id), 1);
            assert_eq!(f.side_of(f.front(id).id), Some(id));
        }
        f.close(f.front(target).id);
        assert_eq!(f.tree, original);
        assert_eq!(f.pair(), [PaneId::FIRST, PaneId::SECOND]);
    }
}
