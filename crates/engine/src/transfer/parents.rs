use super::{Node, Pool, Transfer};
use anyhow::{Result, ensure};
use explorer::Kind;

impl Transfer {
    /// Make the folders between `root` and the destination. Walk only below the root;
    /// concurrent siblings can share a new parent.
    pub(super) async fn ensure_parents(&self, root: &Node, pool: &Pool) -> Result<()> {
        let mut missing = Vec::new();
        let mut current = self.to.parent();
        while &current != root {
            let parent = current.parent();
            ensure!(
                parent != current,
                "Destination is outside the folder it was sent to"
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
