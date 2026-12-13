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
                target: None,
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
            target: None,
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
    let mut left = Pane::new(path.clone());
    let mut right = Pane::new(path.clone());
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
    let mut p = Pane::new(path.clone());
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
    let mut p = Pane::new(path.clone());
    let rows = [".Äpfel", "art", "Ärger", "Äpfel", "Banana"]
        .into_iter()
        .map(|s| Entry {
            name: s.into(),
            kind: Kind::File,
            hidden: s.starts_with('.'),
            size: 3,
            modified: None,
            target: None,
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
    let mut p = Pane::new(path.clone());
    let mut entries: Vec<_> = (0..135)
        .map(|i| Entry {
            name: format!("item-{i}"),
            kind: if i % 7 == 0 { Kind::Folder } else { Kind::File },
            size: i * 47,
            modified: None,
            hidden: i % 5 == 0,
            target: None,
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

#[tokio::test]
async fn prepared_listings_respect_changes_made_while_waiting_for_the_server() -> anyhow::Result<()>
{
    let path = Location::Remote("/".into());
    let mut pane = Pane::new(path.clone());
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
        })
        .collect();
    let (path, listing) = pending.run(path, entries).await?;
    pane.install(Nav::Refresh, path, listing);
    assert_eq!(pane.visible.len(), 1111);
    assert_eq!(pane.at(0).name, "file-1999");
    assert_eq!(pane.at(1110).name, "file-1");
    Ok(())
}
