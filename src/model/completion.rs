//! Complete a folder name without ever connecting to a host on a keystroke.
use super::{Model, PaneId, Request};
use explorer::{Entry, Folder, Kind, Location};
use std::sync::{Arc, OnceLock};

pub struct Suggestions {
    pub prefix: String,
    choices: Arc<OnceLock<Vec<String>>>,
    pub cursor: usize,
}

impl Suggestions {
    pub fn names(&self) -> &[String] {
        self.choices.get().map_or(&[], Vec::as_slice)
    }
    pub fn selected(&self) -> Option<String> {
        self.names()
            .get(self.cursor)
            .map(|name| format!("{}{name}", self.prefix))
    }
    pub fn step(&mut self, step: isize) {
        let n = self.names().len();
        if n > 0 {
            self.cursor = (self.cursor as isize + step).rem_euclid(n as isize) as usize
        }
    }
}

fn candidates(entries: &[Entry], start: &str, hidden: bool) -> Vec<String> {
    let lower = start.to_lowercase();
    let mut names: Vec<&str> = entries
        .iter()
        .filter(|e| e.kind == Kind::Folder && (hidden || !e.hidden || start.starts_with('.')))
        .map(|e| e.name.as_str())
        .filter(|name| {
            name.starts_with(start)
                || (if start.is_ascii() {
                    name.get(..start.len())
                        .is_some_and(|lead| lead.eq_ignore_ascii_case(start))
                } else {
                    name.to_lowercase().starts_with(&lower)
                })
        })
        .collect();
    let by_name = |a: &&str, b: &&str| {
        b.starts_with(start)
            .cmp(&a.starts_with(start))
            .then_with(|| a.cmp(b))
    };
    if names.len() > 6 {
        names.select_nth_unstable_by(6, by_name);
        names.truncate(6);
    }
    names.sort_unstable_by(by_name);
    names.into_iter().map(str::to_owned).collect()
}

fn address(text: &str) -> bool {
    let head = text.split('/').next().unwrap_or("");
    if head.as_bytes().get(1) == Some(&b':')
        && head.as_bytes()[0].is_ascii_alphabetic()
        && !text.contains("://")
    {
        return false;
    }
    !head.contains('\\') && (head.contains(':') || head.contains('@'))
}

fn resolve(folder: &Folder, typed: &str) -> Location {
    if folder.path.is_local() && std::path::Path::new(typed).is_absolute() {
        Location::Local(typed.into())
    } else if typed.is_empty() {
        folder.path.clone()
    } else {
        folder.path.resolve(typed, &folder.home)
    }
}

impl Model {
    pub fn typed_address(&self, side: PaneId, typed: &str) -> Option<anyhow::Result<Request>> {
        let folder = self.pane(side);
        let explicit = address(typed);
        let alias = self.hosts.iter().any(|h| h.alias == typed);
        let listed = folder
            .entries
            .iter()
            .any(|e| e.name == typed && e.kind == Kind::Folder);
        ((explicit || alias) && !listed).then(|| Request::parse(typed))
    }

    pub fn typed_path(&self, side: PaneId, typed: &str) -> Location {
        resolve(self.pane(side), typed)
    }

    pub fn suggest(&self, side: PaneId, typed: &str) -> Option<Suggestions> {
        if typed.is_empty() || address(typed) || typed == "~" {
            return None;
        }
        let folder = self.pane(side);
        let separator = |c| c == '/' || (c == '\\' && cfg!(windows) && folder.path.is_local());
        let split = typed.rfind(separator).map_or(0, |i| i + 1);
        let (prefix, start) = typed.split_at(split);
        let mut parent = resolve(folder, prefix);
        if let Location::Remote(path) = &mut parent
            && path.len() > 1
        {
            path.truncate(path.trim_end_matches('/').len().max(1));
        }
        let hidden = folder.show_hidden;
        let choices = Arc::new(OnceLock::new());
        if parent == folder.path {
            let _ = choices.set(candidates(&folder.entries, start, hidden));
        } else {
            let output = Arc::downgrade(&choices);
            let session = self
                .folders
                .front(side)
                .host()
                .and_then(|host| self.pool.get(host))
                .cloned();
            let wake = self.send.wake.clone();
            let start = start.to_owned();
            self.runtime.spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                if output.strong_count() == 0 {
                    return;
                }
                if let Ok((_, entries)) = engine::files::list(&parent, session.as_deref()).await
                    && let Some(result) = output.upgrade()
                {
                    let _ = result.set(candidates(&entries, &start, hidden));
                    let _ = wake.try_send(());
                }
            });
        }
        Some(Suggestions {
            prefix: prefix.into(),
            choices,
            cursor: 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_folders_match_and_an_explicit_dot_includes_hidden_names() {
        let entries = ["Pictures", "picture books", "private", ".photos", "notes"]
            .into_iter()
            .map(|name| Entry {
                name: name.into(),
                kind: if name == "notes" {
                    Kind::File
                } else {
                    Kind::Folder
                },
                size: 0,
                modified: None,
                hidden: name.starts_with('.'),
                target: None,
                permissions: None,
                details: Default::default(),
            })
            .collect::<Vec<_>>();
        assert_eq!(
            candidates(&entries, "p", false),
            ["picture books", "private", "Pictures"]
        );
        assert_eq!(candidates(&entries, ".", false), [".photos"]);
        assert_eq!(candidates(&entries, "", false).len(), 3);
    }

    #[test]
    fn addresses_are_distinct_from_windows_drives_and_paths() {
        for text in [
            "studio:/srv",
            "me@station",
            "sftp://host/photos",
            "[::1]:/tmp",
        ] {
            assert!(address(text), "{text}")
        }
        for text in [
            r"C:\Temp",
            "D:/Photos",
            "~/team@work",
            "/srv/dir:one",
            "./foo:bar",
        ] {
            assert!(!address(text), "{text}")
        }
    }
}
