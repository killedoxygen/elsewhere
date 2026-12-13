//! Build a read-only comparison. Only checked rows can become transfer jobs.
#[cfg(test)]
mod tests;
use crate::{
    files::{Entry, Kind},
    transfer::{Fingerprint, Guard, Node, Policy, Pool, Transfer},
};
use anyhow::{Result, ensure};
use std::collections::BTreeMap;
use tokio::task::JoinSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difference {
    Local,
    Remote,
    Modified,
    Unsupported,
}

pub struct Change {
    pub relative: String,
    pub difference: Difference,
    pub local: Option<Entry>,
    pub remote: Option<Entry>,
    left: Node,
    right: Node,
    hashes: Option<(Fingerprint, Fingerprint)>,
    pub checked: bool,
}

impl Change {
    pub fn available(&self, upload: bool) -> bool {
        match self.difference {
            Difference::Local => upload,
            Difference::Remote => !upload,
            Difference::Modified => true,
            Difference::Unsupported => false,
        }
    }
    fn transfer(&self, upload: bool) -> Option<Transfer> {
        if !self.available(upload) || !self.checked {
            return None;
        }
        let (source, destination, meta) = if upload {
            (&self.left, &self.right, &self.local)
        } else {
            (&self.right, &self.left, &self.remote)
        };
        let meta = meta.as_ref()?;
        let mut task = Transfer::new(source.clone(), destination.clone(), meta.kind);
        if let Some((a, b)) = self.hashes {
            task.policy = Policy::Replace;
            let (src, dst) = if upload { (a, b) } else { (b, a) };
            task.guard = Some(Guard {
                source: Some(src),
                destination: Some(dst),
                ..Default::default()
            });
        } else if meta.kind == Kind::File {
            task.guard = Some(Guard {
                source_info: Some((meta.size, meta.modified)),
                ..Default::default()
            });
        }
        Some(task)
    }
}
pub struct Plan {
    pub local: Node,
    pub remote: Node,
    pub rows: Vec<Change>,
    pub identical: usize,
    pub hidden: bool,
}
impl Plan {
    pub fn jobs(&self, upload: bool) -> Vec<Transfer> {
        self.rows
            .iter()
            .filter_map(|row| {
                let mut task = row.transfer(upload)?;
                task.root = Some(if upload {
                    self.remote.clone()
                } else {
                    self.local.clone()
                });
                Some(task)
            })
            .collect()
    }
    fn accept(&mut self, change: Option<Change>) {
        if let Some(row) = change {
            self.rows.push(row)
        } else {
            self.identical += 1
        }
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

pub async fn scan(local: Node, remote: Node, pool: Pool, hidden: bool) -> Result<Plan> {
    let mut todo = vec![Folder {
        left: local.clone(),
        right: remote.clone(),
        exists: (true, true),
        prefix: String::new(),
    }];
    let mut plan = Plan {
        local,
        remote,
        rows: Vec::new(),
        identical: 0,
        hidden,
    };
    let mut checks = JoinSet::<Result<Option<Change>>>::new();
    while let Some(folder) = todo.pop() {
        let (left, right) = tokio::try_join!(
            entries(&folder.left, folder.exists.0, &pool),
            entries(&folder.right, folder.exists.1, &pool)
        )?;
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
            if !hidden && sides.iter().flatten().any(|e| e.hidden) {
                continue;
            }
            let left = folder.left.child(&name)?;
            let right = folder.right.child(&name)?;
            let relative = format!("{}{name}", folder.prefix);
            let dir = sides.iter().flatten().all(|e| e.kind == Kind::Folder);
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
                Difference::Local
            } else if a.is_none() {
                Difference::Remote
            } else {
                Difference::Modified
            };
            let mut row = Change {
                relative,
                local: a,
                remote: b,
                left,
                right,
                difference,
                hashes: None,
                checked: difference != Difference::Unsupported,
            };
            if difference == Difference::Modified {
                if checks.len() >= 6 {
                    plan.accept(checks.join_next().await.unwrap()??);
                }
                let sessions = pool.clone();
                checks.spawn(async move {
                    let (a, b) =
                        tokio::try_join!(row.left.digest(&sessions), row.right.digest(&sessions))?;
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
        plan.accept(result??);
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
    Ok(plan)
}
