use super::*;
use anyhow::{Result, ensure};
use std::{collections::BTreeMap, sync::Arc};
use tokio::{sync::Semaphore, task::JoinSet};

#[derive(Clone, Copy, Default)]
pub struct Visibility {
    pub left: bool,
    pub right: bool,
}

impl Visibility {
    fn includes(self, left: Option<&Entry>, right: Option<&Entry>) -> bool {
        (self.left || !left.is_some_and(|e| e.hidden))
            && (self.right || !right.is_some_and(|e| e.hidden))
    }
}

struct Folder {
    left: Node,
    right: Node,
    exists: (bool, bool),
    prefix: String,
}
async fn entries(folder: &Node, exists: bool, pool: &Pool) -> Result<Vec<Entry>> {
    if exists {
        folder.list(pool).await
    } else {
        Ok(vec![])
    }
}

async fn listing(folder: Folder, pool: &Pool) -> Result<(Folder, Vec<Entry>, Vec<Entry>)> {
    let (left, right) = tokio::try_join!(
        entries(&folder.left, folder.exists.0, pool),
        entries(&folder.right, folder.exists.1, pool)
    )?;
    Ok((folder, left, right))
}

pub async fn scan(left: Node, right: Node, pool: Pool, visible: Visibility) -> Result<Plan> {
    scan_filtered(left, right, pool, visible, |_, _| true).await
}

pub async fn scan_filtered(
    left: Node,
    right: Node,
    pool: Pool,
    visible: Visibility,
    accept: impl Fn(&str, bool) -> bool,
) -> Result<Plan> {
    let mut todo = vec![Folder {
        left: left.clone(),
        right: right.clone(),
        exists: (true, true),
        prefix: String::new(),
    }];
    let mut plan = Plan {
        left,
        right,
        rows: Vec::new(),
        matching_roots: 0,
        roots: Vec::new(),
    };
    let mut checks = JoinSet::<Result<Option<Change>>>::new();
    // Hide round trips for small files without filling every read window
    // simultaneously when comparing a directory of large files.
    let streams = Arc::new(Semaphore::new(4));
    let small_limit = if pool.values().any(|s| s.latency().as_millis() >= 10) {
        // Only increase the primary budget when the server has actually
        // accepted additional subsystems on both sides that need them.
        let spare = pool
            .values()
            .map(|s| s.channels.as_ref().map_or(0, |c| c.available_files()))
            .min()
            .unwrap_or(0);
        64 + spare.min(128)
    } else {
        24
    };
    // Bound the number of open directories independently of file reads.
    // The final sort keeps results stable regardless of server response order.
    use futures_util::{StreamExt, stream::FuturesUnordered};
    let directory_limit = crate::transfer::directory_limit(&pool);
    let mut listings = FuturesUnordered::new();
    loop {
        while listings.len() < directory_limit
            && let Some(folder) = todo.pop()
        {
            listings.push(listing(folder, &pool));
        }
        let Some(result) = listings.next().await else {
            break;
        };
        let (folder, left, right) = result?;
        let mut files = BTreeMap::<String, (Option<Entry>, Option<Entry>)>::new();
        for entry in left {
            let key = entry.name.clone();
            files.entry(key).or_default().0 = Some(entry);
        }
        for entry in right {
            let key = entry.name.clone();
            files.entry(key).or_default().1 = Some(entry);
        }
        for (name, (a, b)) in files {
            let sides = [a.as_ref(), b.as_ref()];
            // Never turn a filtered counterpart into an apparent missing file.
            if !visible.includes(a.as_ref(), b.as_ref()) {
                continue;
            }
            let relative = format!("{}{name}", folder.prefix);
            let dir = sides.iter().flatten().all(|e| e.kind == Kind::Folder);
            if !accept(&relative, dir) {
                continue;
            }
            if folder.prefix.is_empty() {
                plan.roots.push(Root {
                    left: a.clone(),
                    right: b.clone(),
                    changes: Vec::new(),
                });
            }
            let left = folder.left.child(&name)?;
            let right = folder.right.child(&name)?;
            let file = sides.iter().flatten().all(|e| e.kind == Kind::File);
            if dir {
                ensure!(
                    relative.matches('/').count() < 128,
                    "Folder tree exceeds 128 levels"
                );
                todo.push(Folder {
                    left: left.clone(),
                    right: right.clone(),
                    exists: (a.is_some(), b.is_some()),
                    prefix: format!("{relative}/"),
                });
                if a.is_some() && b.is_some() {
                    continue;
                }
            }
            let difference = if !dir && !file {
                Difference::Unsupported
            } else if b.is_none() {
                Difference::Left
            } else if a.is_none() {
                Difference::Right
            } else {
                Difference::Modified
            };
            let mut row = Change {
                relative,
                left: a,
                right: b,
                left_path: left,
                right_path: right,
                difference,
                hashes: None,
                source: None,
            };
            row.source = match difference {
                Difference::Left => Some(Side::Left),
                Difference::Right => Some(Side::Right),
                Difference::Modified => row.newer(),
                Difference::Unsupported => None,
            };
            if difference == Difference::Modified {
                if checks.len() >= small_limit {
                    plan.rows.extend(checks.join_next().await.unwrap()??);
                }
                let large = [&row.left, &row.right]
                    .into_iter()
                    .flatten()
                    .any(|e| e.size > 128 * 1024);
                let streams = streams.clone();
                let sessions = pool.clone();
                checks.spawn(async move {
                    let _permit = if large {
                        Some(streams.acquire().await?)
                    } else {
                        None
                    };
                    let (a, b) = tokio::try_join!(
                        row.left_path
                            .compare_digest(&sessions, row.left.as_ref().unwrap()),
                        row.right_path
                            .compare_digest(&sessions, row.right.as_ref().unwrap())
                    )?;
                    if a == b {
                        return Ok(None);
                    }
                    row.hashes = Some((a, b));
                    Ok(Some(row))
                });
            } else {
                plan.rows.push(row);
            }
        }
    }
    while let Some(result) = checks.join_next().await {
        plan.rows.extend(result??);
    }
    plan.rows.sort_by(|a, b| a.relative.cmp(&b.relative));
    // Children carry their own parent chain. Show empty directories separately.
    let mut parents = std::collections::HashSet::new();
    for row in &plan.rows {
        if let Some((parent, _)) = row.relative.rsplit_once('/') {
            parents.insert(parent.to_owned());
        }
    }
    plan.rows.retain(|row| !parents.contains(&row.relative));
    plan.roots.sort_by_cached_key(|root| {
        let entry = root.left.as_ref().or(root.right.as_ref()).unwrap();
        (entry.kind != Kind::Folder, entry.name.to_lowercase())
    });
    plan.index();
    Ok(plan)
}
