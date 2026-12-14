//! Things that are not listed yet are drawn among the things that are, where they will
//! sort. This says which of the two a drawn line is, without building a merged list of a
//! folder that may hold a million rows. Every layout places its lines through it.
use super::Ghost;
use crate::Folder;

pub struct Lines {
    /// The line each ghost is drawn on, in order, and how deep it sits.
    at: Vec<(usize, usize)>,
}

pub(super) enum Line {
    Row(usize),
    /// A ghost, by its place among the ghosts, and its depth in a tree.
    Ghost(usize, usize),
}

impl Lines {
    /// Work out where each ghost goes. The ghosts are put in the order they are drawn,
    /// so the nth one handed back is the nth one on screen.
    pub fn new(folder: &Folder, ghosts: &mut Vec<Ghost>) -> Self {
        let mut slots: Vec<(usize, usize, usize)> = ghosts
            .iter()
            .enumerate()
            .map(|(i, ghost)| {
                let inside = ghost
                    .under
                    .as_ref()
                    .and_then(|container| folder.row_under(container, &ghost.entry));
                let (row, depth) =
                    inside.unwrap_or_else(|| (folder.row_of(folder.slot(&ghost.entry)), 0));
                (row, depth, i)
            })
            .collect();
        // At one row, what is deeper ends the folder above before anything beside that
        // folder begins; things at one depth keep the folder's own order.
        slots.sort_by(|a, b| {
            let among = || {
                let (a, b) = (&ghosts[a.2].entry, &ghosts[b.2].entry);
                match (folder.shown_before(a, b), folder.shown_before(b, a)) {
                    (true, _) => std::cmp::Ordering::Less,
                    (_, true) => std::cmp::Ordering::Greater,
                    _ => std::cmp::Ordering::Equal,
                }
            };
            (a.0.cmp(&b.0))
                .then(b.1.cmp(&a.1))
                .then_with(among)
                .then(a.2.cmp(&b.2))
        });
        let mut sorted: Vec<Ghost> = slots.iter().map(|&(_, _, i)| ghosts[i].clone()).collect();
        std::mem::swap(ghosts, &mut sorted);
        Self {
            at: slots
                .iter()
                .enumerate()
                .map(|(n, &(row, depth, _))| (row + n, depth))
                .collect(),
        }
    }

    pub fn ghost_line(&self, position: usize) -> usize {
        self.at[position].0
    }

    /// Convert a real row to a display index, accounting for placeholders above it.
    pub fn line_of(&self, row: usize) -> usize {
        let mut line = row;
        for &(at, _) in &self.at {
            if at > line {
                break;
            }
            line += 1;
        }
        line
    }

    /// How many lines there are for this many rows.
    pub fn count(&self, rows: usize) -> usize {
        rows + self.at.len()
    }

    pub(super) fn resolve(&self, line: usize) -> Line {
        match self.at.binary_search_by_key(&line, |&(at, _)| at) {
            Ok(ghost) => Line::Ghost(ghost, self.at[ghost].1),
            Err(before) => Line::Row(line - before),
        }
    }

    /// Whether a line is a listed row, so that two chosen rows either side of a ghost do
    /// not run their fills together across it.
    pub fn is_row(&self, line: usize) -> bool {
        matches!(self.resolve(line), Line::Row(_))
    }
}

#[cfg(test)]
mod tests {
    use super::{Ghost, Line, Lines};
    use crate::{
        Entry, Folder, Kind, Location,
        folder::{Mode, Nav},
        view::Mark,
    };

    fn entry(name: &str, kind: Kind) -> Entry {
        Entry {
            name: name.into(),
            kind,
            size: 0,
            modified: None,
            hidden: false,
            target: None,
            details: Default::default(),
            permissions: None,
        }
    }

    fn ghost(id: u64, name: &str, under: Option<Location>) -> Ghost {
        Ghost {
            id,
            entry: entry(name, Kind::File),
            mark: Mark::default(),
            under,
        }
    }

    fn drawn(folder: &Folder, lines: &Lines, ghosts: &[Ghost]) -> Vec<String> {
        (0..lines.count(folder.rows()))
            .map(|line| match lines.resolve(line) {
                Line::Row(row) => folder.at(row).name.clone(),
                Line::Ghost(index, depth) => {
                    format!(
                        "{}{}",
                        ">".repeat(depth),
                        ghosts[index].entry.name.to_uppercase()
                    )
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
            vec![entry("b", Kind::File), entry("d", Kind::File)],
        );
        let mut ghosts = vec![
            ghost(1, "e", None),
            ghost(2, "a", None),
            ghost(3, "c", None),
        ];
        let lines = Lines::new(&folder, &mut ghosts);
        assert_eq!(drawn(&folder, &lines, &ghosts), ["A", "b", "C", "d", "E"]);
        assert_eq!(lines.line_of(0), 1);
        assert_eq!(lines.line_of(1), 3);
    }

    #[test]
    fn in_a_tree_a_ghost_sits_inside_the_folder_it_belongs_to() {
        let path = Location::Remote("/site".into());
        let mut folder = Folder::new(path.clone());
        folder.loaded(
            Nav::Refresh,
            path.clone(),
            vec![entry("src", Kind::Folder), entry("z.txt", Kind::File)],
        );
        folder.set_mode(Mode::Tree);
        folder.unfold(0, true);
        let src = path.child("src");
        folder.supply(
            src.clone(),
            Ok(vec![entry("a.ts", Kind::File), entry("c.ts", Kind::File)]),
        );
        let mut ghosts = vec![
            // A folder that is not open has nowhere inside to show it: it sorts at the top.
            ghost(4, "y.txt", Some(path.child("closed"))),
            ghost(1, "b.ts", Some(src.clone())),
            ghost(3, "a.txt", None),
            ghost(2, "d.ts", Some(src)),
        ];
        let lines = Lines::new(&folder, &mut ghosts);
        assert_eq!(
            drawn(&folder, &lines, &ghosts),
            [
                "src", "a.ts", ">B.TS", "c.ts", ">D.TS", "A.TXT", "Y.TXT", "z.txt"
            ]
        );
    }
}
