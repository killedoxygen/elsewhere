//! Shared recursive search for the file manager and automation.
use crate::{
    files::{Entry, Kind},
    transfer::{Node, Pool, directory_limit},
};
use anyhow::{Result, ensure};
use futures_util::{StreamExt, stream::FuturesOrdered};
use glob::Pattern;
use std::collections::VecDeque;

pub async fn find(
    root: Node,
    pool: &Pool,
    pattern: Pattern,
    hidden: bool,
    mut visit: impl FnMut(&Node, &Entry) -> bool,
    canceled: impl Fn() -> bool,
) -> Result<()> {
    // Visit nearby matches first, in name order even when later directories
    // reply faster. Never follow links or schedule an unbounded set of reads.
    let mut todo = VecDeque::from([(root, 0)]);
    let mut pending = FuturesOrdered::new();
    let limit = directory_limit(pool);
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
            entries.sort_by(|x, y| x.name.cmp(&y.name));
            for entry in entries {
                if !hidden && entry.hidden {
                    continue;
                }
                let child = dir.child(&entry.name)?;
                if canceled() || (pattern.matches(&entry.name) && !visit(&child, &entry)) {
                    return Ok(());
                }
                if entry.kind == Kind::Folder {
                    todo.push_back((child, depth + 1));
                }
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
