//! Moving through a folder with the keyboard, in whichever layout it is drawn.
use super::{Host, Intent, Key};
use crate::{
    Kind,
    folder::{Folder, Mode},
};
use gpui::{Context, KeyDownEvent, Window};
use std::time::{Duration, Instant};

/// Letters typed closer together than this spell one name.
pub(super) const PAUSE: Duration = Duration::from_millis(900);

/// Where an arrow key takes the focus, or what it does instead.
fn step(folder: &Folder, key: &str, across: usize, page: usize) -> Option<Intent> {
    let rows = folder.rows();
    let focus = folder.focus;
    let last = rows.checked_sub(1)?;
    let mode = folder.mode();
    let to = |row: usize| {
        Some(Intent::Select {
            row: row.min(last),
            extend: false,
            toggle: false,
            reveal: true,
        })
    };
    let stride = if mode == Mode::Icons {
        across.max(1)
    } else {
        1
    };
    match key {
        "home" => to(0),
        "end" => to(last),
        "down" => to(focus.map_or(0, |i| (i + stride).min(last))),
        "up" => to(match focus {
            Some(i) if i >= stride => i - stride,
            Some(i) => i,
            None => last,
        }),
        "pagedown" => to(focus.map_or(0, |i| i + page.max(1) * stride)),
        "pageup" => to(focus.map_or(0, |i| i.saturating_sub(page.max(1) * stride))),
        "right" | "left" if mode == Mode::Icons => {
            let i = focus?;
            to(if key == "right" {
                i + 1
            } else {
                i.saturating_sub(1)
            })
        }
        "right" if mode == Mode::Tree => {
            let row = focus?;
            match folder.unfolded(row)? {
                false => Some(Intent::Unfold { row, open: true }),
                // Already open: step inside, when there is an inside.
                true => (row < last && folder.depth(row + 1) > folder.depth(row))
                    .then(|| to(row + 1))
                    .flatten(),
            }
        }
        "left" if mode == Mode::Tree => {
            let row = focus?;
            if folder.unfolded(row) == Some(true) {
                Some(Intent::Unfold { row, open: false })
            } else {
                to(folder.parent_row(row)?)
            }
        }
        "right" if mode == Mode::Columns => {
            let row = focus?;
            (folder.at(row).kind == Kind::Folder).then_some(Intent::Open(row))
        }
        "left" if mode == Mode::Columns => Some(Intent::Up),
        _ => None,
    }
}

/// Handle a key that moves through the folder. True when it was one.
///
/// Call it for keys that carry no command modifier and belong to no field: arrows, Home
/// and End, the page keys, Return, and letters, which jump to the name they spell.
pub fn key<H: Host>(
    host: &mut H,
    key: Key,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut Context<H>,
) -> bool {
    let Some(folder) = host.folder(key) else {
        return false;
    };
    let state = host.state(key);
    let stroke = &event.keystroke;
    let m = stroke.modifiers;
    if m.control || m.alt || m.platform || m.function {
        return false;
    }
    let name = stroke.key.as_str();
    // A page is what the window shows, less the rail and the headings.
    let page = (f32::from(window.viewport_size().height) / kit::metric::ROW) as usize;
    let mut intent = step(folder, name, state.across.get(), page.saturating_sub(4));
    if let Some(Intent::Select { extend, .. }) = &mut intent {
        *extend = m.shift;
    }
    if intent.is_none() && name == "enter" && !event.is_held {
        intent = folder.focus.map(Intent::Open);
    }
    if intent.is_none() {
        let letter = stroke
            .key_char
            .as_deref()
            .filter(|typed| typed.chars().count() == 1 && typed.chars().all(|c| !c.is_control()))
            .filter(|typed| *typed != " " || state.typing().is_some());
        let Some(letter) = letter else {
            return false;
        };
        // A pause starts over, from the row after the one in focus.
        let typed = match state.typing() {
            Some(so_far) => format!("{so_far}{letter}"),
            None => letter.to_owned(),
        };
        let from = match folder.focus {
            Some(row) if typed.chars().count() == 1 => row + 1,
            Some(row) => row,
            None => 0,
        };
        intent = folder.jump(&typed, from).map(|row| Intent::Select {
            row,
            extend: false,
            toggle: false,
            reveal: true,
        });
        *state.typed.borrow_mut() = Some((typed, Instant::now()));
    } else {
        state.stop_typing();
    }
    if let Some(intent) = intent {
        host.act(key, intent, window, cx);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Entry, Location, folder::Nav};

    fn folder(mode: Mode) -> Folder {
        let path = Location::Remote("/".into());
        let mut folder = Folder::new(path.clone());
        let entry = |name: &str, kind| Entry {
            name: name.into(),
            kind,
            size: 0,
            modified: None,
            hidden: false,
            target: None,
            details: Default::default(),
            permissions: None,
        };
        let mut entries = vec![entry("a", Kind::Folder)];
        entries.extend((0..10).map(|i| entry(&format!("f{i}"), Kind::File)));
        folder.loaded(Nav::Refresh, path, entries);
        folder.set_mode(mode);
        folder
    }

    fn lands(intent: Option<Intent>) -> Option<usize> {
        match intent? {
            Intent::Select { row, .. } => Some(row),
            _ => None,
        }
    }

    #[test]
    fn arrows_move_by_one_in_a_list_and_by_a_line_among_icons() {
        let mut list = folder(Mode::List);
        assert_eq!(lands(step(&list, "down", 4, 5)), Some(0));
        list.select(3, false, false);
        assert_eq!(lands(step(&list, "down", 4, 5)), Some(4));
        assert_eq!(lands(step(&list, "pagedown", 4, 5)), Some(8));
        assert_eq!(lands(step(&list, "end", 4, 5)), Some(10));
        assert!(step(&list, "right", 4, 5).is_none());
        let mut icons = folder(Mode::Icons);
        icons.select(1, false, false);
        assert_eq!(lands(step(&icons, "down", 4, 5)), Some(5));
        assert_eq!(lands(step(&icons, "up", 4, 5)), Some(1));
        assert_eq!(lands(step(&icons, "right", 4, 5)), Some(2));
    }

    #[test]
    fn in_a_tree_right_opens_and_left_closes_or_climbs() {
        let mut tree = folder(Mode::Tree);
        tree.select(0, false, false);
        assert!(matches!(
            step(&tree, "right", 1, 5),
            Some(Intent::Unfold { row: 0, open: true })
        ));
        tree.unfold(0, true);
        assert!(step(&tree, "right", 1, 5).is_none());
        assert!(matches!(
            step(&tree, "left", 1, 5),
            Some(Intent::Unfold {
                row: 0,
                open: false
            })
        ));
    }
}
