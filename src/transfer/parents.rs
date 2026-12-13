use super::{Pool, Transfer};
use crate::files::Kind;
use anyhow::{Result, ensure};

impl Transfer {
    /// Walk only below the reviewed root. Concurrent siblings can share a new parent.
    pub(super) async fn ensure_parents(&self, pool: &Pool) -> Result<()> {
        let Some(root) = &self.root else {
            return Ok(());
        };
        let mut missing = Vec::new();
        let mut current = self.to.parent();
        while &current != root {
            let parent = current.parent();
            ensure!(
                parent != current,
                "Destination is outside the reviewed folder"
            );
            missing.push(current);
            current = parent;
        }
        for folder in missing.iter().rev() {
            let stamp = match folder.stamp(pool).await? {
                Some(stamp) => stamp,
                None => {
                    let result = folder.create_dir(pool).await;
                    match folder.stamp(pool).await? {
                        Some(stamp) => stamp,
                        None => {
                            result?;
                            anyhow::bail!("Folder disappeared: {}", folder.label());
                        }
                    }
                }
            };
            ensure!(
                stamp.kind == Kind::Folder,
                "Not a directory: {}",
                folder.label()
            );
        }
        Ok(())
    }
}
