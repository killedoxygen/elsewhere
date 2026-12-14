//! Shared recursive search for the file manager and automation.
use crate::transfer::{Node, Pool, directory_limit};
use anyhow::{Result, ensure};
use explorer::{Entry, Kind};
use futures_util::{StreamExt, stream::FuturesOrdered};
use glob::Pattern;
use std::collections::VecDeque;

/// Results are delivered in traversal order, including progress through
/// folders with no matches. A batch never holds an entire large listing.
pub struct Batch {
    pub folders: usize,
    pub hits: Vec<(Node, Entry)>,
}

pub async fn find(
    root: Node,
    pool: &Pool,
    pattern: Pattern,
    hidden: bool,
    mut visit: impl FnMut(Batch) -> bool,
    canceled: impl Fn() -> bool,
) -> Result<()> {
    // Visit nearby matches first, in name order even when later directories
    // reply faster. Never follow links or schedule an unbounded set of reads.
    let mut todo = VecDeque::from([(root, 0)]);
    let mut pending = FuturesOrdered::new();
    let limit = directory_limit(pool);
    let mut folders = 0;
    let outcome = async {
        while !canceled() {
            while pending.len() < limit
                && let Some((dir, depth)) = todo.pop_front()
            {
                pending.push_back(async move {
                    ensure!(depth < 128, "Folder tree exceeds 128 levels");
                    let entries = dir.list(pool).await?;
                    Ok::<_, anyhow::Error>((dir, depth, entries))
                });
            }
            let Some(result) = pending.next().await else {
                break;
            };
            let (dir, depth, mut entries) = result?;
            folders += 1;
            let mut hits = Vec::new();
            entries.sort_by(|x, y| x.name.cmp(&y.name));
            for entry in entries {
                if !hidden && entry.hidden {
                    continue;
                }
                if canceled() {
                    return Ok(());
                }
                let matched = pattern.matches(&entry.name);
                if matched || entry.kind == Kind::Folder {
                    let child = dir.child(&entry.name)?;
                    if entry.kind == Kind::Folder {
                        todo.push_back((child.clone(), depth + 1));
                    }
                    if matched {
                        hits.push((child, entry));
                        if hits.len() == 64
                            && !visit(Batch {
                                folders,
                                hits: std::mem::take(&mut hits),
                            })
                        {
                            return Ok(());
                        }
                    }
                }
            }
            if !visit(Batch { folders, hits }) {
                break;
            }
        }
        Ok(())
    }
    .await;
    // Let in-flight READDIR operations close their server handles even
    // when the user cancels or the caller has enough matches.
    while pending.next().await.is_some() {}
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn streams_beyond_two_hundred_and_stops_between_batches() -> Result<()> {
        let temp = tempfile::tempdir()?;
        for i in 0..250 {
            std::fs::write(temp.path().join(format!("{i:03}.txt")), [])?;
        }
        let sub = temp.path().join("child");
        std::fs::create_dir(&sub)?;
        std::fs::write(sub.join("last.txt"), [])?;
        std::fs::write(sub.join(".hidden.txt"), [])?;
        for stop in [true, false] {
            let mut rows = vec![];
            let mut folders = 0;
            find(
                Node::Local(temp.path().into()),
                &Pool::new(),
                Pattern::new("*.txt")?,
                false,
                |b| {
                    assert!(b.hits.len() <= 64);
                    folders = b.folders;
                    rows.extend(b.hits);
                    !stop
                },
                || false,
            )
            .await?;
            assert_eq!((folders, rows.len()), if stop { (1, 64) } else { (2, 251) });
            assert_eq!(rows[0].1.name, "000.txt");
        }
        Ok(())
    }
}
