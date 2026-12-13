//! Compare only the focused item and visible rows. Look through the other
//! listing once, on explicit request, without reading either file.
use super::*;
use crate::{files::Entry, pane::Pane};

pub(in crate::ui::views) fn match_note(source: &Entry, target: &Entry) -> Option<&'static str> {
    if source.name != target.name {
        return None;
    }
    Some(if source.kind != target.kind {
        "Different kind"
    } else if source.kind != Kind::File {
        "Same name"
    } else if let (Some(a), Some(b)) = (source.modified, target.modified)
        // SFTP servers can report only whole seconds for a copied timestamp.
        && a.max(b).duration_since(a.min(b)).unwrap_or_default().as_secs() > 0
    {
        if a < b { "Newer here" } else { "Older here" }
    } else if source.size != target.size {
        "Different size"
    } else {
        // Equal metadata does not establish that the contents are the same.
        "Same name"
    })
}

fn find_name(pane: &Pane, name: &str) -> Option<usize> {
    (0..pane.visible.len()).find(|&i| pane.at(i).name == name)
}

impl Desktop {
    pub(in crate::ui::views) fn find_counterpart(&mut self, source: Side) {
        let Some(entry) = self.app.pane(source).selection().next() else {
            return;
        };
        let other = source.opposite();
        let pane = self.app.pane(other);
        let Some(row) = find_name(pane, &entry.name) else {
            let message = if pane.search.is_empty() {
                "No visible item with the same name in the other folder."
            } else {
                "No match in the filtered list. Clear the other folder’s filter and try again."
            };
            return self.app.notice(message);
        };
        self.app.apply(Action::Select {
            side: other,
            row,
            extend: false,
            toggle: false,
            reveal: true,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry, Location, Nav, Pane, find_name, match_note};
    use crate::files::Kind;
    use std::time::{Duration, UNIX_EPOCH};

    fn file(name: &str, secs: u64) -> Entry {
        Entry {
            name: name.into(),
            kind: Kind::File,
            size: 1,
            modified: Some(UNIX_EPOCH + Duration::from_secs(secs)),
            hidden: false,
            target: None,
        }
    }

    #[test]
    fn hints_never_claim_content_equality() {
        let a = file("notes", 10);
        let b = file("notes", 12);
        assert_eq!(match_note(&a, &b), Some("Newer here"));
        assert_eq!(match_note(&b, &a), Some("Older here"));
        assert_eq!(match_note(&a, &a), Some("Same name"));
        let mut local = file("notes", 10);
        local.modified = Some(UNIX_EPOCH + Duration::from_millis(10_523));
        assert_eq!(match_note(&local, &a), Some("Same name"));
        local.size = 3;
        assert_eq!(match_note(&local, &a), Some("Different size"));
        assert_eq!(match_note(&a, &file("Notes", 10)), None);
    }

    #[test]
    fn jump_uses_display_order_and_respects_the_filter() {
        let path = Location::Remote("/".into());
        let mut pane = Pane::new(path.clone());
        pane.loaded(Nav::Refresh, path, vec![file("A", 1), file("B", 2)]);
        pane.descending = true;
        pane.sort();
        assert_eq!(find_name(&pane, "A"), Some(1));
        pane.search = "B".into();
        pane.filter();
        assert_eq!(find_name(&pane, "A"), None);
    }
}
