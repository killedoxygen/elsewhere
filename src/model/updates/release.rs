//! GitHub Releases is the trust source for both the version and the asset digest.
//! Derive download URLs from the repository, tag and package naming convention.
use super::changelog::{self, Entry};
use anyhow::{Context, Result, ensure};
use hex::FromHex;
use reqwest::{Client, Response};
use semver::Version;
use serde::Deserialize;
use std::{path::Path, time::Duration};
use tokio::io::AsyncWriteExt;

pub const RELEASES: &str = "https://github.com/killedoxygen/elsewhere/releases";
const FEED: &str = "https://api.github.com/repos/killedoxygen/elsewhere/releases";
const MAX_FEED: usize = 4 * 1024 * 1024;
const MAX_PACKAGE: u64 = 128 * 1024 * 1024;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    published_at: Option<String>,
    body: Option<String>,
    assets: Vec<Asset>,
}

impl Release {
    fn version_for(&self, current: &Version) -> Option<Version> {
        let version = Version::parse(self.tag_name.strip_prefix('v')?).ok()?;
        if self.draft || (current.pre.is_empty() && (self.prerelease || !version.pre.is_empty())) {
            return None;
        }
        Some(version)
    }
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: u64,
    digest: Option<String>,
}

#[derive(Clone)]
pub struct Package {
    pub version: Version,
    name: String,
    size: u64,
    pub digest: [u8; 32],
}

fn client() -> Result<Client> {
    Ok(Client::builder()
        .user_agent(concat!("Elsewhere/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .build()?)
}

pub async fn check() -> Result<(Option<Package>, Vec<Entry>)> {
    let current = &*changelog::INSTALLED;
    // A long run of prereleases can push the stable build off the first page.
    let stable = current.pre.is_empty();
    let url = if stable {
        format!("{FEED}/latest")
    } else {
        FEED.to_owned()
    };
    let mut response = client()?
        .get(url)
        .timeout(Duration::from_secs(30))
        .send()
        .await?
        .error_for_status()?;
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            data.len() + chunk.len() <= MAX_FEED,
            "Release list too large"
        );
        data.extend_from_slice(&chunk);
    }
    let releases = if stable {
        vec![serde_json::from_slice(&data)?]
    } else {
        serde_json::from_slice(&data)?
    };
    let package = select(
        &releases,
        current,
        std::env::consts::OS,
        std::env::consts::ARCH,
    )?;
    Ok((package, notes(&releases, current)))
}

fn notes(releases: &[Release], current: &Version) -> Vec<Entry> {
    let feed = releases
        .iter()
        .filter_map(|release| {
            let version = release.version_for(current)?;
            Some(Entry::published(
                version,
                release.published_at.as_deref(),
                release.body.as_deref().unwrap_or_default(),
            ))
        })
        .collect();
    changelog::history(current, feed)
}

fn select(
    releases: &[Release],
    current: &Version,
    os: &str,
    arch: &str,
) -> Result<Option<Package>> {
    let newest = releases
        .iter()
        .filter_map(|release| {
            let version = release.version_for(current)?;
            version
                .cmp_precedence(current)
                .is_gt()
                .then_some((version, &release.assets))
        })
        .max_by(|a, b| a.0.cmp_precedence(&b.0));
    let Some((version, assets)) = newest else {
        return Ok(None);
    };
    let name = asset_name(&version, os, arch);
    let asset = assets
        .iter()
        .find(|a| a.name == name && a.state == "uploaded")
        .context("No matching download for this computer")?;
    ensure!(
        (1..=MAX_PACKAGE).contains(&asset.size),
        "Invalid download size"
    );
    let digest = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .and_then(|s| <[u8; 32]>::from_hex(s).ok())
        .context("Missing SHA-256 for this download")?;
    Ok(Some(Package {
        version,
        name,
        size: asset.size,
        digest,
    }))
}

pub(super) fn asset_name(version: &Version, os: &str, arch: &str) -> String {
    let arch = if arch == "aarch64" { "arm64" } else { arch };
    let extension = if os == "linux" { "AppImage" } else { "zip" };
    format!("elsewhere-{version}-{os}-{arch}.{extension}")
}

impl Package {
    pub async fn download(&self, path: &Path) -> Result<()> {
        let url = format!("{RELEASES}/download/v{}/{}", self.version, self.name);
        let response = client()?
            .get(url)
            .timeout(Duration::from_secs(600))
            .send()
            .await?
            .error_for_status()?;
        self.save(response, path).await
    }

    async fn save(&self, mut response: Response, path: &Path) -> Result<()> {
        let mut file = tokio::fs::File::create_new(path).await?;
        let mut received = 0;
        while let Some(chunk) = response.chunk().await? {
            received += chunk.len() as u64;
            ensure!(received <= self.size, "Download exceeds its published size");
            file.write_all(&chunk).await?;
        }
        ensure!(received == self.size, "Incomplete download");
        file.flush().await?;
        file.sync_all().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release(version: &str) -> Release {
        serde_json::from_value(json!({
            "tag_name": format!("v{version}"),
            "draft": false,
            "prerelease": version.contains('-'),
            "assets": [{
                "name": format!("elsewhere-{version}-linux-x86_64.AppImage"),
                "state": "uploaded",
                "size": 4,
                "digest": format!("sha256:{}", "ab".repeat(32)),
            }]
        }))
        .unwrap()
    }

    fn newest(current: &str, list: Vec<Release>) -> Option<Version> {
        select(&list, &current.parse().unwrap(), "linux", "x86_64")
            .unwrap()
            .map(|p| p.version)
    }

    #[test]
    fn stable_skips_drafts_and_prereleases_even_if_mislabeled() {
        let mut draft = release("3.0.0");
        draft.draft = true;
        let mut preview = release("2.0.0-preview");
        preview.prerelease = false;
        let mut flagged = release("2.0.0");
        flagged.prerelease = true;
        let releases = vec![draft, preview, flagged, release("bogus"), release("1.2.0")];
        let current = Version::new(1, 0, 0);
        let log = notes(&releases, &current);
        assert_eq!(log[0].version, Version::new(1, 2, 0));
        assert_eq!(log[1].version, current);
        assert_eq!(newest("1.0.0", releases), Some(Version::new(1, 2, 0)));
        assert_eq!(
            newest("1.2.0", vec![release("1.2.0+build"), release("1.1.0")]),
            None
        );
    }

    #[test]
    fn notes_survive_missing_metadata_and_cover_skipped_releases() {
        let mut next = release("1.1.0");
        next.body = Some("Switch folders with the keyboard.\n\n## Downloads".into());
        next.published_at = Some("invalid".into());
        let feed = [next, release("1.2.0"), release("1.1.0")];
        let log = notes(&feed, &Version::new(1, 0, 0));
        assert_eq!(log[0].version, Version::new(1, 2, 0));
        assert_eq!(log[1].summary, "Switch folders with the keyboard.");
        assert!(log[1].date.is_none());
        assert_eq!(log[2].version, Version::new(1, 0, 0));
    }

    #[test]
    fn dev_builds_follow_semver_including_the_final_release() {
        let releases = vec![release("0.0.1-dev.10"), release("0.0.1-dev.3")];
        assert_eq!(
            newest("0.0.1-dev.2", releases).unwrap().to_string(),
            "0.0.1-dev.10"
        );
        assert_eq!(
            newest("0.0.1-dev.10", vec![release("0.0.1")]),
            Some(Version::new(0, 0, 1))
        );
    }

    #[test]
    fn require_the_exact_uploaded_asset_and_its_digest() {
        let v = Version::new(1, 0, 0);
        let mut r = release("1.1.0");
        assert!(select(&[release("1.1.0")], &v, "windows", "aarch64").is_err());
        // The installer can appear before the update ZIP in GitHub's asset list.
        let mut installer = release("1.1.0").assets.pop().unwrap();
        installer.name = "elsewhere-1.1.0-macos-arm64.dmg".into();
        installer.digest = Some(format!("sha256:{}", "cd".repeat(32)));
        r.assets[0].name = "elsewhere-1.1.0-macos-arm64.zip".into();
        r.assets.insert(0, installer);
        let package = select(&[r], &v, "macos", "aarch64").unwrap().unwrap();
        assert_eq!(package.digest, [0xab; 32]);
        for digest in [
            None,
            Some("sha256:0".to_owned()),
            Some("md5:bad".to_owned()),
        ] {
            let mut r = release("1.1.0");
            r.assets[0].digest = digest;
            assert!(select(&[r], &v, "linux", "x86_64").is_err());
        }
        let mut r = release("1.1.0");
        r.assets[0].size = MAX_PACKAGE + 1;
        assert!(select(&[r], &v, "linux", "x86_64").is_err());
    }

    #[tokio::test]
    async fn only_a_complete_response_can_be_prepared() {
        let package = select(
            &[release("1.1.0")],
            &Version::new(1, 0, 0),
            "linux",
            "x86_64",
        )
        .unwrap()
        .unwrap();
        for body in ["abc", "abcd", "abcde"] {
            let dir = tempfile::tempdir().unwrap();
            let response = http::Response::new(body).into();
            let result = package.save(response, &dir.path().join("download")).await;
            assert_eq!(result.is_ok(), body.len() == 4);
        }
    }
}
