use super::*;
#[test]
fn focus_follows_selected_files_when_the_listing_refreshes() {
    let path = Location::Remote("/".into());
    let mut pane = Pane::new(path.clone());
    let entries = |values: &[&str]| {
        values
            .iter()
            .map(|name| Entry {
                name: (*name).into(),
                kind: Kind::File,
                size: 0,
                modified: None,
                hidden: false,
            })
            .collect()
    };
    pane.loaded(Nav::Refresh, path.clone(), entries(&["a", "b", "c"]), false);
    pane.select(1, false, false);
    pane.loaded(Nav::Refresh, path.clone(), entries(&["0", "a", "b"]), false);
    assert_eq!(pane.focus, Some(2));
    assert_eq!(pane.selection().next().unwrap().name, "b");
    pane.loaded(Nav::Refresh, path, entries(&["0", "a"]), false);
    assert!(pane.selected.is_empty());
    assert_eq!(pane.focus, None);
}

#[test]
fn folders_stay_first_and_filter_resets_selection() {
    let mut p = Pane::new(Location::Remote("/".into()));
    let files = ["z", "A", "b", ".dot"]
        .into_iter()
        .map(|s| Entry {
            name: s.into(),
            kind: if s == "b" { Kind::Folder } else { Kind::File },
            size: 1,
            modified: None,
            hidden: s.starts_with('.'),
        })
        .collect();
    p.loaded(Nav::Go, Location::Remote("/tmp".into()), files, false);
    assert_eq!(p.at(0).name, "b");
    assert_eq!(p.at(1).name, "A");
    p.descending = true;
    p.sort(false);
    assert_eq!(p.at(0).name, "b");
    assert_eq!(p.at(1).name, "z");
    p.select(0, false, false);
    p.select(2, true, false);
    assert_eq!(p.selection().count(), 3);
    p.search = "a".into();
    p.filter(false);
    assert!(p.selected.is_empty());
    assert_eq!(p.visible.len(), 1);
    p.loaded(Nav::Back, Location::Remote("/".into()), vec![], false);
    assert_eq!(p.forward[0].label(), "/tmp");
    assert!(p.search.is_empty());
}
