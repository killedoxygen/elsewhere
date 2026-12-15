//! Things that are not listed yet are drawn among the things that are, where they will
//! sort. This says which of the two a drawn line is, without building a merged list of a
//! folder that may hold a million rows. Every layout places its lines through it.
use super::{Ghost, Mark, Target};
use crate::{Entry, Folder};

pub(super) struct Lines<'a> {
    pub folder: &'a Folder,
    ghosts: Vec<Slot>,
}

struct Slot {
    at: usize,
    depth: usize,
    ghost: Ghost,
}

/// One visible item, with the same identity and selection in every layout.
pub(super) struct Shown<'a> {
    pub entry: &'a Entry,
    pub target: Target,
    pub depth: usize,
    pub selected: bool,
    pub mark: Mark,
}

impl<'a> Lines<'a> {
    pub fn new(folder: &'a Folder, ghosts: Vec<Ghost>) -> Self {
        let mut ghosts: Vec<_> = ghosts
            .into_iter()
            .map(|ghost| {
                let inside = ghost
                    .under
                    .as_ref()
                    .and_then(|container| folder.row_under(container, &ghost.entry));
                let (at, depth) =
                    inside.unwrap_or_else(|| (folder.row_of(folder.slot(&ghost.entry)), 0));
                Slot { at, depth, ghost }
            })
            .collect();
        // Finish a nested folder before its siblings. Stable sorting preserves
        // arrival order when two pending entries have the same sort key.
        ghosts.sort_by(|a, b| {
            a.at.cmp(&b.at)
                .then(b.depth.cmp(&a.depth))
                .then_with(|| folder.display_order(&a.ghost.entry, &b.ghost.entry))
        });
        for (before, slot) in ghosts.iter_mut().enumerate() {
            slot.at += before;
        }
        Self { folder, ghosts }
    }

    /// Convert a real row to a display index, accounting for placeholders above it.
    pub fn line_of(&self, row: usize) -> usize {
        let mut line = row;
        for slot in &self.ghosts {
            if slot.at > line {
                break;
            }
            line += 1;
        }
        line
    }

    pub fn count(&self) -> usize {
        self.folder.rows() + self.ghosts.len()
    }

    fn slot(&self, at: usize) -> Result<usize, usize> {
        self.ghosts.binary_search_by_key(&at, |slot| slot.at)
    }

    /// A ghost between two selected rows keeps their fills apart.
    pub fn selected(&self, at: usize) -> bool {
        at < self.count()
            && self
                .slot(at)
                .is_err_and(|before| self.folder.selected.contains(&(at - before)))
    }

    pub fn resolve(&self, at: usize, mark: impl FnOnce(usize, &Entry) -> Mark) -> Shown<'_> {
        match self.slot(at) {
            Ok(i) => {
                let Slot { ghost, depth, .. } = &self.ghosts[i];
                Shown {
                    entry: &ghost.entry,
                    target: Target::Ghost(ghost.id),
                    depth: *depth,
                    selected: false,
                    mark: ghost.mark.clone(),
                }
            }
            Err(before) => {
                let row = at - before;
                let entry = self.folder.at(row);
                Shown {
                    entry,
                    target: Target::Row(row),
                    depth: self.folder.depth(row),
                    selected: self.folder.selected.contains(&row),
                    mark: mark(row, entry),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Ghost, Lines, Target};
    use crate::{
        Entry, Folder, Kind, Location,
        folder::{Mode, Nav},
        view::Mark,
    };

    fn ghost(id: u64, name: &str, under: Option<Location>) -> Ghost {
        Ghost {
            id,
            entry: Entry::new(name, Kind::File),
            mark: Mark::default(),
            under,
        }
    }

    fn drawn(lines: &Lines) -> Vec<String> {
        (0..lines.count())
            .map(|at| {
                let item = lines.resolve(at, |_, _| Mark::default());
                match item.target {
                    Target::Row(_) => item.entry.name.clone(),
                    Target::Ghost(_) => {
                        format!(
                            "{}{}",
                            ">".repeat(item.depth),
                            item.entry.name.to_uppercase()
                        )
                    }
                }
            })
            .collect()
    }

    #[test]
    fn ghosts_are_drawn_where_they_will_sort() {
        let path = Location::Remote("/".into());
        let mut folder = Folder::new(path.clone());
        folder.loaded(
            Nav::Refresh,
            path,
            vec![Entry::new("b", Kind::File), Entry::new("d", Kind::File)],
        );
        folder.select_all();
        let ghosts = vec![
            ghost(1, "e", None),
            ghost(2, "a", None),
            ghost(3, "c", None),
        ];
        let lines = Lines::new(&folder, ghosts);
        assert_eq!(drawn(&lines), ["A", "b", "C", "d", "E"]);
        assert_eq!(lines.line_of(0), 1);
        assert_eq!(lines.line_of(1), 3);
        let pending = lines.resolve(2, |_, _| panic!("only listed files request marks"));
        assert!(matches!(pending.target, Target::Ghost(3)));
        assert!(!pending.selected);
        assert!(lines.selected(1) && !lines.selected(2) && lines.selected(3));
    }

    #[test]
    fn in_a_tree_a_ghost_sits_inside_the_folder_it_belongs_to() {
        let path = Location::Remote("/site".into());
        let mut folder = Folder::new(path.clone());
        folder.loaded(
            Nav::Refresh,
            path.clone(),
            vec![
                Entry::new("src", Kind::Folder),
                Entry::new("z.txt", Kind::File),
            ],
        );
        folder.set_mode(Mode::Tree);
        folder.unfold(0, true);
        let src = path.child("src");
        folder.supply(
            src.clone(),
            Ok(vec![
                Entry::new("a.ts", Kind::File),
                Entry::new("c.ts", Kind::File),
            ]),
        );
        let ghosts = vec![
            // A folder that is not open has nowhere inside to show it: it sorts at the top.
            ghost(4, "y.txt", Some(path.child("closed"))),
            ghost(1, "b.ts", Some(src.clone())),
            ghost(3, "a.txt", None),
            ghost(2, "d.ts", Some(src)),
        ];
        let lines = Lines::new(&folder, ghosts);
        assert_eq!(
            drawn(&lines),
            [
                "src", "a.ts", ">B.TS", "c.ts", ">D.TS", "A.TXT", "Y.TXT", "z.txt"
            ]
        );
    }
}
