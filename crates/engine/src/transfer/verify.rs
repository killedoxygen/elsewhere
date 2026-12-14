//! Interrupted copies, uncertain renames and explicit verification all
//! compare the actual bytes. Only full comparisons consume the final EOF.
use super::{Fingerprint, Node, Pool, Progress, Stamp, Transfer, stream::Reader};
use crate::remote::channels::Lane;
use anyhow::{Result, ensure};
use explorer::Kind;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use tokio::io::AsyncReadExt;

struct Checking<'a>(&'a AtomicU64);

impl Drop for Checking<'_> {
    fn drop(&mut self) {
        self.0.store(0, Relaxed);
    }
}

impl Transfer {
    pub(super) async fn already_published(
        &self,
        pool: &Pool,
        source: &Stamp,
        dest: &Stamp,
        progress: &Progress,
    ) -> Result<bool> {
        if dest.kind != Kind::File || source.size != dest.size {
            return Ok(false);
        }
        let expected = self.guard.as_ref().and_then(|g| g.source);
        let verify = progress.verify.load(Relaxed);
        let mut hash = (verify || expected.is_some()).then(Sha256::new);
        if !progress
            .same_file(
                (&self.from, source),
                (&self.to, dest),
                pool,
                hash.as_mut(),
                None,
            )
            .await?
        {
            return Ok(false);
        }
        if let Some(hash) = hash {
            let actual = Fingerprint::from(hash.finalize());
            if expected.is_some_and(|value| value != actual) {
                return Ok(false);
            }
            if verify {
                progress.record_verified(actual);
            }
        }
        progress.reused.fetch_add(dest.size, Relaxed);
        progress.bytes.fetch_add(dest.size, Relaxed);
        Ok(true)
    }
}

impl Progress {
    pub(super) fn record_verified(&self, hash: Fingerprint) {
        self.verified.fetch_add(1, Relaxed);
        if self.source.get().is_some_and(|s| s.kind == Kind::File) {
            let _ = self
                .digest
                .set(hash.iter().map(|b| format!("{b:02x}")).collect());
        }
    }

    /// Compare a closed staging file with a second read of the source.
    pub(super) async fn verify_copy(
        &self,
        source: &Node,
        temp: &Node,
        pool: &Pool,
        stamp: &Stamp,
        written: &Stamp,
        lane: Option<&Lane<'_>>,
    ) -> Result<Fingerprint> {
        let mut hash = Sha256::new();
        ensure!(
            self.same_file(
                (source, stamp),
                (temp, written),
                pool,
                Some(&mut hash),
                lane
            )
            .await?,
            "Verification failed. The original destination is unchanged."
        );
        Ok(hash.finalize().into())
    }

    pub(super) async fn same_file(
        &self,
        (source, stamp): (&Node, &Stamp),
        (dest, written): (&Node, &Stamp),
        pool: &Pool,
        hash: Option<&mut Sha256>,
        lane: Option<&Lane<'_>>,
    ) -> Result<bool> {
        self.check()?;
        let (mut original, mut saved) = tokio::try_join!(
            source.open_copy(pool, self, stamp.size, lane),
            dest.open_copy(pool, self, written.size, lane)
        )?;
        if !self
            .matches_bytes(&mut original, &mut saved, stamp.size, hash)
            .await?
        {
            return Ok(false);
        }
        // Some providers, including FTP, acknowledge completion only at EOF.
        let (mut a, mut b) = ([0; 1], [0; 1]);
        let (a, b) = tokio::try_join!(original.read(&mut a), saved.read(&mut b))?;
        if a != 0 || b != 0 {
            return Ok(false);
        }
        drop((original, saved));
        let (now, after) = tokio::try_join!(source.file(pool), dest.file(pool))?;
        self.check()?;
        Ok(&now == stamp && &after == written)
    }

    /// The caller can continue reading both streams at the first unverified byte.
    pub(super) async fn matches_bytes(
        &self,
        source: &mut Reader,
        copy: &mut Reader,
        mut left: u64,
        mut hash: Option<&mut Sha256>,
    ) -> Result<bool> {
        let meter = self
            .source
            .get()
            .filter(|s| s.kind == Kind::File)
            .map(|_| Checking(&self.checking));
        let size = left.min(128 * 1024) as usize;
        let (mut a, mut b) = (vec![0; size], vec![0; size]);
        while left > 0 {
            self.check()?;
            if let Some(meter) = &meter {
                meter.0.store(left, Relaxed);
            }
            let len = left.min(size as u64) as usize;
            tokio::try_join!(
                source.read_exact(&mut a[..len]),
                copy.read_exact(&mut b[..len])
            )?;
            if a[..len] != b[..len] {
                return Ok(false);
            }
            if let Some(hasher) = &mut hash {
                hasher.update(&a[..len]);
            }
            left -= len as u64;
        }
        self.check()?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn reader(data: &[u8]) -> Reader {
        Box::new(Cursor::new(data.to_owned()))
    }

    #[tokio::test]
    async fn a_verified_prefix_leaves_the_tail_unread() -> Result<()> {
        let progress = Progress::default();
        let data = vec![47; 128 * 1024 + 19];
        let prefix = &data[..data.len() - 3];
        let mut original = reader(&data);
        let mut hash = Sha256::new();
        assert!(
            progress
                .matches_bytes(
                    &mut original,
                    &mut reader(prefix),
                    prefix.len() as u64,
                    Some(&mut hash)
                )
                .await?
        );
        assert_eq!(hash.finalize(), Sha256::digest(prefix));
        let mut tail = Vec::new();
        original.read_to_end(&mut tail).await?;
        assert_eq!(tail, &data[prefix.len()..]);
        Ok(())
    }

    #[tokio::test]
    async fn failed_and_cancelled_checks_clear_the_progress_indicator() -> Result<()> {
        let progress = Progress::default();
        progress
            .source
            .set(Stamp {
                kind: Kind::File,
                size: 2,
                modified: None,
                mode: None,
            })
            .unwrap();
        assert!(
            !progress
                .matches_bytes(&mut reader(b"ab"), &mut reader(b"ac"), 2, None)
                .await?
        );
        assert_eq!(progress.checking.load(Relaxed), 0);
        assert!(
            progress
                .matches_bytes(&mut reader(b"ab"), &mut reader(b"a"), 2, None)
                .await
                .is_err()
        );
        assert_eq!(progress.checking.load(Relaxed), 0);
        let (_writer, stalled) = tokio::io::duplex(16);
        let mut original: Reader = Box::new(stalled);
        let mut saved = reader(b"ab");
        {
            let check = progress.matches_bytes(&mut original, &mut saved, 2, None);
            tokio::pin!(check);
            tokio::select! {
                biased;
                _ = &mut check => panic!("the source has no bytes yet"),
                _ = std::future::ready(()) => assert_eq!(progress.checking.load(Relaxed), 2)
            }
        }
        assert_eq!(progress.checking.load(Relaxed), 0);
        Ok(())
    }

    #[tokio::test]
    async fn verification_rejects_equal_length_corruption() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let source = temp.path().join("source");
        let copy = temp.path().join("staged");
        std::fs::write(&source, b"abcd")?;
        std::fs::write(&copy, b"abXd")?;
        let (source, copy, pool) = (Node::Local(source), Node::Local(copy), Pool::new());
        let err = Progress::default()
            .verify_copy(
                &source,
                &copy,
                &pool,
                &source.file(&pool).await?,
                &copy.file(&pool).await?,
                None,
            )
            .await
            .unwrap_err();
        assert!(err.to_string().contains("Verification failed"));
        Ok(())
    }
}
