use super::*;

#[test]
fn select_all_before_the_first_listing_is_empty() {
    for mode in Mode::ALL {
        let mut pane = Folder::new(Location::Remote("/".into()));
        pane.set_mode(mode);
        pane.select_all();
        assert!(pane.selected.is_empty());
        assert_eq!(pane.selected_bytes(), 0);
    }
}

#[test]
fn focus_follows_selected_files_when_the_listing_refreshes() {
    let path = Location::Remote("/".into());
    let mut pane = Folder::new(path.clone());
    let entries = |values: &[&str]| {
        values
            .iter()
            .map(|name| Entry {
                name: (*name).into(),
                kind: Kind::File,
                size: 0,
                modified: None,
                hidden: false,
                target: None,
                details: Default::default(),
                permissions: None,
            })
            .collect()
    };
    pane.loaded(Nav::Refresh, path.clone(), entries(&["a", "b", "c"]));
    pane.select(1, false, false);
    pane.loaded(Nav::Refresh, path.clone(), entries(&["0", "a", "b"]));
    assert_eq!(pane.focus, Some(2));
    assert_eq!(pane.selection().next().unwrap().name, "b");
    pane.loaded(Nav::Refresh, path, entries(&["0", "a"]));
    assert!(pane.selected.is_empty());
    assert_eq!(pane.focus, None);
}

#[test]
fn returning_to_parent_reveals_the_previous_folder_in_every_view() {
    for mode in Mode::ALL {
        let home = Location::Remote("/home/demo".into());
        let mut pane = Folder::new(home.clone());
        pane.set_mode(mode);
        let children = || vec![named("aaa", Kind::Folder, 0), named("src", Kind::Folder, 0)];
        pane.loaded(Nav::Go, home.child("src"), vec![]);
        pane.loaded(Nav::Back, home.clone(), children());
        assert_eq!(pane.focus, Some(1));
        assert_eq!(pane.scroll_to, Some(1));
        assert_eq!(pane.forward.last(), Some(&home.child("src")));
        pane.loaded(Nav::Forward, home.child("src"), vec![]);
        assert!(pane.selected.is_empty());
        pane.loaded(Nav::Go, home, children());
        assert_eq!(pane.selection().next().unwrap().name, "src");
    }
}

#[test]
fn folders_stay_first_and_filter_resets_selection() {
    let mut p = Folder::new(Location::Remote("/".into()));
    let files = ["z", "A", "b", ".dot"]
        .into_iter()
        .map(|s| Entry {
            name: s.into(),
            kind: if s == "b" { Kind::Folder } else { Kind::File },
            size: 1,
            modified: None,
            hidden: s.starts_with('.'),
            target: None,
            details: Default::default(),
            permissions: None,
        })
        .collect();
    p.loaded(Nav::Go, Location::Remote("/tmp".into()), files);
    assert_eq!(p.at(0).name, "b");
    assert_eq!(p.at(1).name, "A");
    p.descending = true;
    p.sort();
    assert_eq!(p.at(0).name, "b");
    assert_eq!(p.at(1).name, "z");
    p.select(0, false, false);
    p.select(2, true, false);
    assert_eq!(p.selection().count(), 3);
    p.search = "a".into();
    p.filter();
    assert!(p.selected.is_empty());
    assert_eq!(p.visible.len(), 1);
    p.loaded(Nav::Back, Location::Remote("/".into()), vec![]);
    assert_eq!(p.forward[0].label(), "/tmp");
    assert!(p.search.is_empty());
}
#[test]
fn visibility_follows_each_pane_and_keeps_the_selection() {
    let path = Location::Remote("/".into());
    let mut left = Folder::new(path.clone());
    let mut right = Folder::new(path.clone());
    let files = || {
        [".env", "notes"]
            .into_iter()
            .map(|name| Entry {
                name: name.into(),
                kind: Kind::File,
                size: 0,
                modified: None,
                hidden: name.starts_with('.'),
                target: None,
                details: Default::default(),
                permissions: None,
            })
            .collect()
    };
    for pane in [&mut left, &mut right] {
        pane.loaded(Nav::Refresh, path.clone(), files());
        pane.select(0, false, false);
    }
    left.toggle_hidden();
    assert_eq!(left.focus, Some(1));
    assert_eq!(left.anchor, Some(1));
    assert_eq!(right.visible.len(), 1);
    assert_eq!(right.focus, Some(0));
    left.loaded(Nav::Refresh, path, files());
    assert_eq!(left.visible.len(), 2);
    left.select(0, false, true);
    left.toggle_hidden();
    assert_eq!(left.selection().next().unwrap().name, "notes");
    assert_eq!(left.focus, None);
}

#[test]
fn ranges_and_toggles_preserve_counts_order_and_file_bytes() {
    let path = Location::Remote("/".into());
    let mut p = Folder::new(path.clone());
    let entries = (0..83)
        .map(|i| Entry {
            name: format!("item-{i:03}"),
            kind: if i % 13 == 0 {
                Kind::Folder
            } else {
                Kind::File
            },
            size: i * 479,
            modified: None,
            hidden: i % 8 == 0,
            target: None,
            details: Default::default(),
            permissions: None,
        })
        .collect();
    p.loaded(Nav::Go, path, entries);
    let mut expected = std::collections::BTreeSet::new();
    let mut random = fastrand::Rng::with_seed(19);
    for _ in 0..2000 {
        let row = random.usize(0..p.visible.len());
        match random.u8(0..10) {
            0 => {
                p.select_all();
                expected = (0..p.visible.len()).collect();
            }
            1 => {
                let anchor = p.anchor.unwrap_or(row);
                p.select(row, true, false);
                expected = (anchor.min(row)..=anchor.max(row)).collect();
            }
            2 => {
                p.select(row, false, false);
                expected = [row].into();
            }
            _ => {
                p.select(row, false, true);
                if !expected.insert(row) {
                    expected.remove(&row);
                }
            }
        }
        let bytes: u64 = expected
            .iter()
            .map(|&i| p.at(i))
            .filter(|e| e.kind == Kind::File)
            .map(|e| e.size)
            .sum();
        assert_eq!(p.selected_bytes(), bytes);
        assert_eq!(p.selected.len(), expected.len());
        assert!(p.selected.iter().eq(expected.iter().copied()));
    }
}

#[test]
fn changing_and_widening_a_filter_includes_new_matches() {
    let path = Location::Remote("/".into());
    let mut p = Folder::new(path.clone());
    let rows = [".Äpfel", "art", "Ärger", "Äpfel", "Banana"]
        .into_iter()
        .map(|s| Entry {
            name: s.into(),
            kind: Kind::File,
            hidden: s.starts_with('.'),
            size: 3,
            modified: None,
            target: None,
            details: Default::default(),
            permissions: None,
        })
        .collect();
    p.loaded(Nav::Go, path, rows);
    for (q, count) in [("ä", 2), ("Äp", 1), ("Ä", 2), ("AN", 1), ("", 4), ("ä", 2)] {
        p.search = q.into();
        p.filter();
        assert_eq!(p.visible.len(), count);
    }
    p.select_all();
    p.toggle_hidden();
    assert_eq!(p.total(), 5);
    assert_eq!(p.visible.len(), 3);
    assert_eq!(p.selected_bytes(), 6);
    assert!(!p.selection().any(|e| e.hidden));
    p.descending = true;
    p.sort();
    assert_eq!(p.at(0).name, "Ärger");
    assert_eq!(p.at(2).name, ".Äpfel");
}

#[test]
fn reversed_ranges_and_search_history_agree_with_the_displayed_files() {
    let path = Location::Remote("/".into());
    let mut p = Folder::new(path.clone());
    let mut entries: Vec<_> = (0..135)
        .map(|i| Entry {
            name: format!("item-{i}"),
            kind: if i % 7 == 0 { Kind::Folder } else { Kind::File },
            size: i * 47,
            modified: None,
            hidden: i % 5 == 0,
            target: None,
            details: Default::default(),
            permissions: None,
        })
        .collect();
    p.loaded(Nav::Go, path.clone(), entries.clone());
    for column in [Column::Name, Column::Size, Column::Modified] {
        p.column = column;
        for descending in [true, false, true] {
            p.descending = descending;
            p.sort();
            for query in [
                "i",
                "item-",
                "item-1",
                "item-12",
                "item-1",
                "item-9",
                "",
                "no matches",
                "",
            ] {
                p.search = query.to_owned();
                p.filter();
                let mut expected: Vec<_> = entries
                    .iter()
                    .filter(|e| (p.show_hidden || !e.hidden) && e.name.contains(query))
                    .collect();
                expected.sort_by(|a, b| {
                    let key = |e: &Entry| (column == Column::Size).then_some(e.size);
                    let cmp = key(a).cmp(&key(b)).then(a.name.cmp(&b.name));
                    (a.kind != Kind::Folder)
                        .cmp(&(b.kind != Kind::Folder))
                        .then(if descending { cmp.reverse() } else { cmp })
                });
                assert_eq!(p.visible.len(), expected.len());
                assert!(expected.iter().enumerate().all(|(i, e)| p.at(i) == *e));
                if expected.len() > 4 {
                    p.select(2, false, false);
                    p.select(expected.len() - 2, true, false);
                    p.select(0, false, true);
                    let sum = p
                        .selection()
                        .filter(|e| e.kind == Kind::File)
                        .map(|e| e.size)
                        .sum::<u64>();
                    assert_eq!(p.selected_bytes(), sum);
                }
            }
            let old: Vec<_> = p.selection().filter(|e| !e.hidden).cloned().collect();
            p.toggle_hidden();
            assert!(p.selection().eq(old.iter()));
        }
    }
    p.select_all();
    let before = p.selected_bytes();
    entries[1].size += 1;
    p.loaded(Nav::Refresh, path, entries);
    assert_eq!(p.selected_bytes(), before + 1);
}

#[test]
fn prepared_listings_respect_changes_made_while_waiting_for_the_server() {
    let path = Location::Remote("/".into());
    let mut pane = Folder::new(path.clone());
    let pending = pane.prepare(Nav::Refresh);
    pane.search = "file-1".into();
    pane.column = Column::Size;
    pane.descending = true;
    pane.toggle_hidden();
    let entries = (0..2000)
        .map(|i| Entry {
            name: format!("file-{i}"),
            size: i,
            hidden: i % 2 == 0,
            kind: Kind::File,
            modified: None,
            target: None,
            details: Default::default(),
            permissions: None,
        })
        .collect();
    let listing = pending.build(&path, entries);
    pane.install(Nav::Refresh, path, listing);
    assert_eq!(pane.visible.len(), 1111);
    assert_eq!(pane.at(0).name, "file-1999");
    assert_eq!(pane.at(1110).name, "file-1");
}

fn named(name: &str, kind: Kind, size: u64) -> Entry {
    Entry {
        name: name.into(),
        kind,
        size,
        modified: None,
        hidden: name.starts_with('.'),
        target: None,
        details: Default::default(),
        permissions: None,
    }
}

fn tree() -> Folder {
    let root = Location::Remote("/site".into());
    let mut folder = Folder::new(root.clone());
    folder.loaded(
        Nav::Refresh,
        root,
        vec![
            named("src", Kind::Folder, 0),
            named("tests", Kind::Folder, 0),
            named("app.ts", Kind::File, 10),
        ],
    );
    folder.set_mode(Mode::Tree);
    folder
}

#[test]
fn a_tree_opens_folders_in_place_and_selects_across_depths() {
    let mut folder = tree();
    assert_eq!(folder.rows(), 3);
    assert_eq!(folder.unfolded(0), Some(false));
    assert_eq!(folder.unfolded(2), None);
    folder.unfold(0, true);
    let src = Location::Remote("/site/src".into());
    assert_eq!(folder.wanted(), vec![src.clone()]);
    // Asked once: a second frame does not start a second read.
    assert!(folder.wanted().is_empty());
    assert_eq!(folder.rows(), 3);
    folder.supply(
        src.clone(),
        Ok(vec![
            named("main.ts", Kind::File, 4),
            named("lib", Kind::Folder, 0),
            named(".cache", Kind::File, 9),
        ]),
    );
    let names: Vec<_> = (0..folder.rows())
        .map(|i| (folder.depth(i), folder.at(i).name.clone()))
        .collect();
    assert_eq!(
        names,
        [
            (0, "src".into()),
            (1, "lib".into()),
            (1, "main.ts".into()),
            (0, "tests".into()),
            (0, "app.ts".into()),
        ]
    );
    assert_eq!(folder.relative(2), "src/main.ts");
    assert_eq!(folder.parent_row(2), Some(0));
    assert_eq!(folder.location(2), src.child("main.ts"));
    folder.select(2, false, false);
    folder.select(4, true, false);
    assert_eq!(folder.selected.len(), 3);
    assert_eq!(folder.selected_bytes(), 14);
    // Closing the folder drops what was chosen inside it and keeps the rest.
    folder.unfold(0, false);
    assert_eq!(folder.rows(), 3);
    let kept: Vec<_> = folder.selection().map(|e| e.name.clone()).collect();
    assert_eq!(kept, ["tests", "app.ts"]);
}

#[test]
fn a_folder_chosen_with_its_contents_is_sent_once() {
    let mut folder = tree();
    folder.unfold(0, true);
    folder.supply(
        Location::Remote("/site/src".into()),
        Ok(vec![named("main.ts", Kind::File, 4)]),
    );
    folder.select_all();
    let paths: Vec<_> = folder
        .selected_paths()
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    assert_eq!(paths, ["src", "tests", "app.ts"]);
}

#[test]
fn columns_read_the_parents_and_the_folder_they_peek_into() {
    let path = Location::Remote("/home/sam/site".into());
    let mut folder = Folder::new(path.clone());
    folder.loaded(Nav::Refresh, path, vec![named("src", Kind::Folder, 0)]);
    assert!(folder.wanted().is_empty());
    folder.set_mode(Mode::Columns);
    let parents: Vec<_> = ["/", "/home", "/home/sam"]
        .map(|p| Location::Remote(p.into()))
        .into();
    assert_eq!(folder.ancestors(3), parents);
    assert_eq!(folder.wanted(), parents);
    folder.select(0, false, false);
    assert_eq!(
        folder.peek(),
        Some(Location::Remote("/home/sam/site/src".into()))
    );
    assert_eq!(folder.wanted().len(), 1);
}

#[test]
fn an_incoming_name_finds_its_place_in_any_order() {
    let path = Location::Remote("/".into());
    let mut folder = Folder::new(path.clone());
    folder.loaded(
        Nav::Refresh,
        path,
        vec![
            named("b", Kind::Folder, 0),
            named("d", Kind::Folder, 0),
            named("a.txt", Kind::File, 1),
            named("c.txt", Kind::File, 3),
        ],
    );
    assert_eq!(folder.slot(&named("c", Kind::Folder, 0)), 1);
    assert_eq!(folder.slot(&named("b.txt", Kind::File, 2)), 3);
    folder.set_descending(true);
    // Shown as d, b, c.txt, a.txt.
    assert_eq!(folder.slot(&named("c", Kind::Folder, 0)), 1);
    assert_eq!(folder.slot(&named("b.txt", Kind::File, 2)), 3);
    folder.set_folders_first(false);
    folder.set_descending(false);
    // Shown as a.txt, b, c.txt, d.
    assert_eq!(folder.at(1).name, "b");
    assert_eq!(folder.slot(&named("b.txt", Kind::File, 2)), 2);
    folder.sort_by(Column::Kind);
    let kinds: Vec<_> = (0..4).map(|i| folder.at(i).name.clone()).collect();
    assert_eq!(kinds, ["b", "d", "a.txt", "c.txt"]);
}

#[test]
fn typing_jumps_to_the_next_name_that_starts_that_way() {
    let folder = tree();
    assert_eq!(folder.jump("t", 0), Some(1));
    assert_eq!(folder.jump("A", 0), Some(2));
    assert_eq!(folder.jump("s", 1), Some(0));
    assert_eq!(folder.jump("zz", 0), None);
}

#[test]
fn parent_order_is_reused_and_only_new_listings_and_sort_changes_invalidate_it() {
    let mut folder = tree();
    let at = Location::Remote("/site/src".into());
    let mut hidden = named(".hidden", Kind::File, 5);
    hidden.hidden = true;
    folder.supply(
        at.clone(),
        Ok(vec![
            named("b", Kind::File, 4),
            named("dir", Kind::Folder, 0),
            named("a", Kind::File, 7),
            hidden,
        ]),
    );
    let original = folder.branch_order(&at).unwrap();
    assert_eq!(&*original, &[1, 2, 0]);
    folder.search = "s".into();
    folder.filter();
    folder.supply(Location::Remote("/site/tests".into()), Ok(vec![]));
    assert!(Arc::ptr_eq(&original, &folder.branch_order(&at).unwrap()));
    folder.set_descending(true);
    assert_eq!(&*folder.branch_order(&at).unwrap(), &[1, 0, 2]);
    assert_eq!(&*original, &[1, 2, 0]);
    folder.show_hidden = true;
    folder.filter();
    assert_eq!(&*folder.branch_order(&at).unwrap(), &[1, 0, 2, 3]);
    folder.supply(at.clone(), Ok(vec![named("c", Kind::File, 1)]));
    assert_eq!(&*folder.branch_order(&at).unwrap(), &[0]);
    folder.supply(at.clone(), Err("disconnected".into()));
    assert!(folder.branch_order(&at).is_none());
}

#[test]
fn insertion_and_arrivals_follow_expanded_branches_and_filters() {
    let mut folder = tree();
    let src = folder.location(0);
    folder.select(0, false, false);
    assert_eq!(folder.insertion_parent(), None);
    folder.unfold(0, true);
    folder.supply(src.clone(), Ok(vec![named("app.ts", Kind::File, 1)]));
    assert_eq!(folder.insertion_parent(), Some(0));
    let child = folder.displayed("src/app.ts").unwrap();
    folder.select(child, false, false);
    assert_eq!(folder.insertion_parent(), Some(0));
    assert_ne!(folder.displayed("app.ts"), Some(child));
    assert!(folder.shows_arrival(Some(&src), "new"));
    assert!(!folder.shows_arrival(Some(&src), ".hidden"));
    folder.unfold(0, false);
    assert!(!folder.shows_arrival(Some(&src), "new"));
    assert_eq!(folder.displayed("src/app.ts"), None);
    folder.search = "TEST".into();
    folder.filter();
    assert_eq!(folder.displayed("app.ts"), None);
    assert!(!folder.shows_arrival(None, "new"));
    assert!(folder.shows_arrival(None, "tests.md"));
}
