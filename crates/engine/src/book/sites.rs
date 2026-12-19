//! Saved site records never contain an authentication secret. Imports use
//! explicit allowlists so unrelated fields in another client's export stay out.
use crate::address::Request;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Site {
    pub id: u64,
    pub name: String,
    pub address: String,
    #[serde(default)]
    pub production: bool,
}

impl Site {
    pub fn new(name: &str, address: &str) -> Result<Self> {
        let name = name.trim();
        ensure!(
            !name.is_empty() && !name.contains(['\n', '\r', '\0']),
            "Enter a site name."
        );
        let request = Request::parse(address)?;
        Ok(Self {
            id: fastrand::u64(..),
            name: name.into(),
            address: request.address(),
            production: false,
        })
    }

    fn conflicts_with(&self, other: &Self) -> bool {
        self.address == other.address || self.name.eq_ignore_ascii_case(&other.name)
    }

    /// Match the account, protocol and port regardless of starting folder.
    pub fn matches_host(&self, host: &str) -> bool {
        Request::parse(&self.address).is_ok_and(|r| r.host == host)
    }
}

impl super::Book {
    pub fn save_site(&mut self, id: Option<u64>, name: &str, address: &str) -> Result<()> {
        let mut site = Site::new(name, address)?;
        ensure!(
            !self
                .sites
                .iter()
                .any(|s| Some(s.id) != id && s.conflicts_with(&site)),
            "A site with that name or address is already kept."
        );
        if let Some(id) = id {
            site.id = id;
            site.production = self.sites.iter().any(|s| s.id == id && s.production);
        }
        self.replace_site(site);
        Ok(())
    }

    pub fn import_sites(&mut self, import: Import) {
        for site in import.sites {
            if !self.sites.iter().any(|s| s.conflicts_with(&site)) {
                self.sites.push(site);
            }
        }
    }

    pub fn production_site(&self, host: &str) -> Option<&Site> {
        self.sites
            .iter()
            .find(|site| site.production && site.matches_host(host))
    }
}

fn imported(protocol: &str, hostname: &str, user: &str, port: &str, name: &str) -> Result<Site> {
    ensure!(
        !hostname.is_empty()
            && !hostname.contains(['@', '/', '?', '#'])
            && !user.contains(['@', ':', '/', '?', '#']),
        "Unsupported account or host"
    );
    let scheme = match protocol {
        // FileZilla 0 tries AUTH TLS, 4 requires it, and 6 is plain FTP.
        // Keep TLS mandatory for 0. Skip 3 (implicit FTPS) during preview.
        "6" | "ftp" => "ftp",
        "1" | "sftp" => "sftp",
        "0" | "4" | "ftps" => "ftps",
        "9" | "webdavs" | "davs" => "webdavs",
        _ => anyhow::bail!("Unsupported protocol"),
    };
    let mut address = format!("{scheme}://");
    if !user.is_empty() {
        address.push_str(user);
        address.push('@');
    }
    if hostname.contains(':') && !hostname.starts_with('[') {
        address.push_str(&format!("[{hostname}]"));
    } else {
        address.push_str(hostname);
    }
    if !port.is_empty() {
        address.push_str(&format!(":{}", port.parse::<u16>()?));
    }
    Site::new(if name.is_empty() { hostname } else { name }, &address)
}

#[derive(Clone, Default)]
pub struct Import {
    pub sites: Vec<Site>,
    pub skipped: usize,
}

impl Import {
    pub fn read(path: &Path) -> Result<Self> {
        let file = std::fs::File::open(path)?;
        ensure!(
            file.metadata()?.len() < 8 * 1024 * 1024,
            "Bookmark file exceeds 8 MiB."
        );
        let mut xml = zeroize::Zeroizing::new(String::new());
        std::io::Read::read_to_string(&mut std::io::Read::take(file, 8 * 1024 * 1024), &mut xml)?;
        Self::parse(&xml)
    }
    fn parse(xml: &str) -> Result<Self> {
        let xml = xml.find("<plist ").map_or(xml, |i| &xml[i..]);
        let doc = roxmltree::Document::parse(xml)
            .context("Choose a FileZilla XML or Cyberduck .duck bookmark.")?;
        let mut out = Self::default();
        for node in doc
            .descendants()
            .filter(|n| n.has_tag_name("Server") || n.has_tag_name("dict"))
        {
            let field = |tag: &str| {
                node.children()
                    .find(|c| c.has_tag_name(tag))
                    .and_then(|c| c.text())
                    .unwrap_or_default()
            };
            let plist = |key: &str| {
                node.children()
                    .find(|c| c.has_tag_name("key") && c.text() == Some(key))
                    .and_then(|c| c.next_sibling_element())
                    .and_then(|c| c.text())
                    .unwrap_or_default()
            };
            let site = if node.has_tag_name("Server") {
                imported(
                    field("Protocol"),
                    field("Host"),
                    field("User"),
                    field("Port"),
                    field("Name"),
                )
            } else {
                imported(
                    plist("Protocol"),
                    plist("Hostname"),
                    plist("Username"),
                    plist("Port"),
                    plist("Nickname"),
                )
            };
            match site {
                Ok(s) if !out.sites.iter().any(|e| e.address == s.address) => out.sites.push(s),
                _ => out.skipped += 1,
            }
        }
        ensure!(
            !out.sites.is_empty(),
            "No supported sites found in this bookmark file."
        );
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::Book;

    #[test]
    fn merging_an_edit_does_not_restore_sites_deleted_elsewhere() -> Result<()> {
        let mut previous = Book::default();
        previous.save_site(None, "Studio", "studio")?;
        previous.save_site(None, "Archive", "archive")?;
        let mut next = previous.clone();
        next.save_site(Some(previous.sites[1].id), "Lab", "studio")?;
        let mut shared = previous.clone();
        shared.sites.remove(0);
        shared.save_site(None, "Lab", "other")?;
        shared.merge(&previous, &next);
        assert_eq!(shared.sites.len(), 2);
        assert_eq!(shared.sites[0], next.sites[0]);
        assert_eq!(shared.sites[1].address, "other");
        Ok(())
    }

    #[test]
    fn filezilla_import_preserves_transport_protection() -> Result<()> {
        for protocol in ["0", "4"] {
            let site = imported(protocol, "studio.invalid", "alice", "21", "Studio")?;
            assert!(site.address.starts_with("ftps://"));
        }
        assert!(imported("3", "studio.invalid", "alice", "990", "Studio").is_err());
        assert!(
            imported("6", "studio.invalid", "alice", "21", "Studio")?
                .address
                .starts_with("ftp://")
        );
        Ok(())
    }
    #[test]
    fn imports_allowlisted_fields_only() -> Result<()> {
        let data = Import::parse(
            "<Servers><Server><Host>example.test</Host><User>alice</User><Protocol>1</Protocol><Port>22</Port><Name>Lab</Name><Pass>never-save</Pass></Server><Server><Host>bad</Host><Protocol>2</Protocol></Server></Servers>",
        )?;
        assert_eq!(data.skipped, 1);
        assert_eq!(data.sites[0].address, "alice@example.test:22");
        assert!(!serde_json::to_string(&data.sites)?.contains("never-save"));
        assert_eq!(Import::parse("<plist version='1.0'><dict><key>Hostname</key><string>server.test</string><key>Protocol</key><string>ftps</string></dict></plist>")?.sites.len(),1);
        Ok(())
    }
}
