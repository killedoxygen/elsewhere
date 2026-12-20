//! An interactive search walks the tree once. Edits filter the names already
//! seen while outstanding directory reads continue, including on slow hosts.
use super::TabId;
use crate::model::{Event, Model, PaneId, Sender};
use anyhow::Result;
use engine::transfer::{Node, Pool, directory_limit};
use explorer::{Entry, Kind, Location};
use futures_util::{StreamExt, stream::FuturesUnordered};
use std::{
    collections::VecDeque,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::watch;

pub struct Hit {
    pub parent: Arc<Location>,
    pub name: String,
    pub kind: Kind,
    folded: Option<String>,
}

impl Hit {
    fn key(&self) -> &str {
        self.folded.as_deref().unwrap_or(&self.name)
    }
}

#[derive(Clone)]
enum Query {
    Text(String),
    Glob(glob::Pattern),
}

impl Query {
    fn new(text: &str) -> Result<Self> {
        let text = text.trim().to_lowercase();
        Ok(if text.contains(['*', '?', '[']) {
            Self::Glob(glob::Pattern::new(&text)?)
        } else {
            Self::Text(text)
        })
    }

    fn matches(&self, hit: &Hit) -> bool {
        let name = hit.key();
        match self {
            Self::Text(text) => name.contains(text),
            Self::Glob(pattern) => pattern.matches(name),
        }
    }
}

pub struct Search {
    pub root: Node,
    pub query: String,
    pub result: Option<Result<()>>,
    pub rows: Vec<Arc<Hit>>,
    pub scanned: usize,
    pub tab: TabId,
    pub(in crate::model) id: u64,
    hidden: bool,
    changes: Option<watch::Sender<(u64, Query)>>,
}

impl Model {
    pub fn find(&mut self, side: PaneId, text: String) {
        let Some(root) = self.node(side) else { return };
        let tab = self.folders.front(side);
        let folder = &tab.folder;
        let mut search = self
            .search
            .take()
            .filter(|s| s.tab == tab.id && s.root == root && s.hidden == folder.show_hidden)
            .unwrap_or_else(|| Search {
                root: root.clone(),
                query: String::new(),
                result: None,
                rows: Vec::new(),
                scanned: 0,
                tab: tab.id,
                id: 0,
                hidden: folder.show_hidden,
                changes: None,
            });
        let previous = std::mem::replace(&mut search.query, text);
        let query = Query::new(&search.query);
        // A small completed set can narrow in the same frame, with no
        // round trip or empty frame between keystrokes.
        if let Ok(Query::Text(part)) = &query
            && !part.is_empty()
            && matches!(search.result, Some(Ok(_)))
            && search.rows.len() <= 1024
            && !previous.contains(['*', '?', '['])
            && part.contains(&previous.trim().to_lowercase())
        {
            search.rows.retain(|hit| hit.key().contains(part));
            self.search = Some(search);
            return;
        }
        search.id = fastrand::u64(..);
        search.rows.clear();
        search.scanned = 0;
        search.result = None;
        match query {
            Ok(Query::Text(s)) if s.is_empty() => search.changes = None,
            Err(_) => {
                search.result = Some(Err(anyhow::anyhow!("Check the brackets in your search.")))
            }
            Ok(query) => {
                let request = (search.id, query);
                if let Some(tx) = &search.changes {
                    tx.send_replace(request);
                } else {
                    let (tx, rx) = watch::channel(request);
                    let seed = (!folder.loading).then(|| folder.entries.clone());
                    let mut pool = Pool::new();
                    if let Some(host) = root.host()
                        && let Some(remote) = self.pool.get(host)
                    {
                        pool.insert(host.to_owned(), remote.clone());
                    }
                    self.runtime.spawn(scan(
                        root,
                        seed,
                        folder.show_hidden,
                        pool,
                        rx,
                        self.send.clone(),
                    ));
                    search.changes = Some(tx);
                }
            }
        }
        self.search = Some(search);
    }
}

// Directory entries already contain their type on common local filesystems.
// Avoid stat, readlink and permissions lookups for every name in the tree.
fn local_names(path: &Path, hidden: bool) -> Result<Vec<(String, Kind)>> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if !hidden && name.starts_with('.') {
            continue;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if !hidden && entry.metadata()?.file_attributes() & 2 != 0 {
                continue;
            }
        }
        let Ok(file) = entry.file_type() else {
            continue;
        };
        let kind = if file.is_symlink() {
            Kind::Link
        } else if file.is_dir() {
            Kind::Folder
        } else if file.is_file() {
            Kind::File
        } else {
            Kind::Other
        };
        names.push((name, kind));
    }
    Ok(names)
}

async fn read_names(dir: &Node, pool: &Pool, hidden: bool) -> Result<Vec<(String, Kind)>> {
    match dir {
        Node::Local(path) => {
            let path = path.clone();
            tokio::task::spawn_blocking(move || local_names(&path, hidden)).await?
        }
        Node::Remote(..) => Ok(dir
            .list(pool)
            .await?
            .into_iter()
            .filter(|e| hidden || !e.hidden)
            .map(|e| (e.name, e.kind))
            .collect()),
    }
}

// Bound the reusable index, never the number of matches. Very large searches
// continue streaming and start a fresh walk only if edited after this limit.
const CACHE: usize = 250_000;
const FLUSH: Duration = Duration::from_millis(32);

async fn scan(
    root: Node,
    seed: Option<Arc<Vec<Entry>>>,
    hidden: bool,
    pool: Pool,
    mut changes: watch::Receiver<(u64, Query)>,
    send: Sender,
) {
    let limit = directory_limit(&pool);
    let pool = &pool;
    'walk: loop {
        let mut todo = VecDeque::from([(root.clone(), 0)]);
        let mut reads = FuturesUnordered::new();
        let mut index: Vec<Arc<Hit>> = Vec::new();
        let mut overflow = false;
        let mut scanned = 0;
        let mut skipped = 0;
        let (mut id, mut query) = changes.borrow_and_update().clone();
        let mut hits = Vec::new();
        let mut last = Instant::now();
        let mut first = true;
        loop {
            // Let a slow subfolder finish independently of its siblings.
            while reads.len() < limit
                && let Some((dir, depth)) = todo.pop_front()
            {
                let initial = seed.as_ref().filter(|_| depth == 0);
                reads.push(async move {
                    let names = match initial {
                        Some(entries) => Ok(entries
                            .iter()
                            .filter(|e| hidden || !e.hidden)
                            .map(|e| (e.name.clone(), e.kind))
                            .collect()),
                        None => read_names(&dir, pool, hidden).await,
                    };
                    (dir, depth, names)
                });
            }
            let done = reads.is_empty();
            if done || first && !hits.is_empty() || last.elapsed() >= FLUSH {
                first &= hits.is_empty();
                send.send(Event::Found(id, scanned, std::mem::take(&mut hits)));
                last = Instant::now();
                if done {
                    let result = if skipped == 0 {
                        Ok(())
                    } else {
                        Err(anyhow::anyhow!("Could not search {skipped} folders."))
                    };
                    send.send(Event::SearchFinished(id, result));
                }
            }
            let (dir, depth, names) = tokio::select! {
                biased;
                change = changes.changed() => {
                    if change.is_err() || overflow {
                        // Allow outstanding server requests to close their handles.
                        while reads.next().await.is_some() {}
                        if change.is_err() { return }
                        continue 'walk;
                    }
                    (id, query) = changes.borrow_and_update().clone();
                    hits.clear();
                    first = true;
                    for chunk in index.chunks(1024) {
                        if changes.has_changed().unwrap_or(true) { break }
                        hits.extend(chunk.iter().filter(|hit| query.matches(hit)).cloned());
                    }
                    continue;
                }
                // Flush partial batches even if the remaining server reads stall.
                _ = tokio::time::sleep(FLUSH.saturating_sub(last.elapsed())), if !hits.is_empty() => continue,
                Some(result) = reads.next(), if !done => result,
            };
            let Ok(mut names) = names else {
                skipped += 1;
                continue;
            };
            scanned += 1;
            names.sort_unstable_by(|a, b| a.0.cmp(&b.0));
            let parent = Arc::new(dir.location());
            for (name, kind) in names {
                if kind == Kind::Folder {
                    if depth >= 127 {
                        skipped += 1;
                    } else if let Ok(child) = dir.child(&name) {
                        todo.push_back((child, depth + 1));
                    }
                }
                let folded = name
                    .chars()
                    .any(char::is_uppercase)
                    .then(|| name.to_lowercase());
                let hit = Arc::new(Hit {
                    parent: parent.clone(),
                    name,
                    kind,
                    folded,
                });
                if query.matches(&hit) {
                    hits.push(hit.clone());
                    if first && hits.len() == 32 {
                        send.send(Event::Found(id, scanned, std::mem::take(&mut hits)));
                        first = false;
                        last = Instant::now();
                    }
                }
                if index.len() < CACHE {
                    index.push(hit);
                } else {
                    overflow = true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn search(model: &mut Model, text: &str) -> Vec<String> {
        model.find(model.folders.active, text.into());
        let start = Instant::now();
        loop {
            model.update();
            let search = model.search.as_ref().unwrap();
            if let Some(result) = &search.result {
                assert!(result.is_ok(), "{result:?}");
                return search.rows.iter().map(|hit| hit.name.clone()).collect();
            }
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn refinements_reuse_the_walk_and_ignore_old_results() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let sub = root.join("notes");
        fs::create_dir(&sub)?;
        fs::write(root.join("Résumé.txt"), [])?;
        fs::write(sub.join("report.TXT"), [])?;
        fs::create_dir(sub.join(".hidden"))?;
        fs::write(sub.join(".hidden/private.txt"), [])?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(root, sub.join("loop"))?;
        let mut model = Model::for_test();
        let side = model.folders.active;
        model.pane_mut(side).path = Location::Local(root.to_owned());
        model.pane_mut(side).entries = Arc::new(engine::files::read_local(root, false)?);
        assert_eq!(search(&mut model, ".txt"), ["Résumé.txt", "report.TXT"]);
        assert_eq!(model.search.as_ref().unwrap().scanned, 2);
        // A refinement must require no further reads, even of nested folders.
        fs::rename(&sub, root.join("moved"))?;
        model.find(side, "*".into());
        model.find(side, "absent".into());
        assert_eq!(search(&mut model, "RE?ORT.*"), ["report.TXT"]);
        assert_eq!(search(&mut model, "résu"), ["Résumé.txt"]);
        // A refinement is already available before processing another event.
        model.find(side, "RÉSUMÉ".into());
        assert_eq!(model.search.as_ref().unwrap().rows.len(), 1);
        assert!(model.search.as_ref().unwrap().result.is_some());
        assert_eq!(search(&mut model, ".txt").len(), 2);
        assert_eq!(search(&mut model, "résu"), ["Résumé.txt"]);
        assert_eq!(
            *model.search.as_ref().unwrap().rows[0].parent,
            Location::Local(root.to_owned())
        );
        model.find(side, "[".into());
        assert!(matches!(
            model.search.as_ref().unwrap().result,
            Some(Err(_))
        ));
        model.find(side, String::new());
        assert!(model.search.as_ref().unwrap().changes.is_none());
        Ok(())
    }
}
