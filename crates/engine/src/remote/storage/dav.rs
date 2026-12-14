use super::*;
use futures_util::TryStreamExt;
use reqwest::{Client, Method, RequestBuilder, StatusCode, Url};
use std::time::Duration;
use tokio_util::io::{ReaderStream, StreamReader};
use zeroize::Zeroizing;

pub(super) struct Dav {
    origin: Url,
    client: Client,
    user: String,
    password: Zeroizing<String>,
}

impl Dav {
    pub fn new(a: &Address, secret: &str) -> Result<Self> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(60))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            origin: Url::parse(&a.endpoint)?,
            client,
            user: a.user.clone(),
            password: secret.to_owned().into(),
        })
    }
    fn url(&self, path: &str) -> Url {
        let mut u = self.origin.clone();
        u.path_segments_mut()
            .unwrap()
            .clear()
            .extend(path.trim_start_matches('/').split('/'));
        u
    }
    fn request(&self, method: &str, path: &str) -> Result<RequestBuilder> {
        let r = self
            .client
            .request(Method::from_bytes(method.as_bytes())?, self.url(path));
        Ok(if self.user.is_empty() {
            r
        } else {
            r.basic_auth(&self.user, Some(self.password.as_str()))
        })
    }
    async fn props(&self, path: &str, list: bool) -> Result<Option<Vec<Entry>>> {
        let mut target = if list {
            format!("{}/", path.trim_end_matches('/'))
        } else {
            path.to_owned()
        };
        let mut res = loop {
            const PROPERTIES: &str = concat!(
                r#"<D:propfind xmlns:D="DAV:"><D:prop>"#,
                "<D:resourcetype/><D:getcontentlength/><D:getlastmodified/><D:creationdate/>",
                "</D:prop></D:propfind>"
            );
            let res = self
                .request("PROPFIND", &target)?
                .header("Depth", if list { "1" } else { "0" })
                .header("Content-Type", "application/xml; charset=utf-8")
                .body(PROPERTIES)
                .send()
                .await?;
            if res.status() == StatusCode::NOT_FOUND {
                return Ok(None);
            }
            if res.status().is_redirection() && !target.ends_with('/') {
                target.push('/');
                continue;
            }
            ensure!(
                res.status() == StatusCode::MULTI_STATUS,
                "WebDAV listing failed ({})",
                res.status()
            );
            break res;
        };
        let mut body = Vec::new();
        while let Some(chunk) = res.chunk().await? {
            ensure!(
                body.len() + chunk.len() <= 64 * 1024 * 1024,
                "Directory response exceeds 64 MiB"
            );
            body.extend_from_slice(&chunk);
        }
        let doc = roxmltree::Document::parse(std::str::from_utf8(&body)?)?;
        let mut entries = Vec::new();
        let base = path.trim_end_matches('/');
        for response in doc
            .root_element()
            .children()
            .filter(|n| n.has_tag_name("response"))
        {
            let href = response
                .children()
                .find(|n| n.has_tag_name("href"))
                .and_then(|n| n.text())
                .context("Missing WebDAV path")?;
            let url = self.url(&target).join(href)?;
            let raw = percent_encoding::percent_decode_str(url.path()).decode_utf8()?;
            let value = raw.trim_end_matches('/');
            let name = if list {
                if value == base {
                    continue;
                }
                let name = value
                    .strip_prefix(base)
                    .and_then(|s| s.strip_prefix('/'))
                    .context("Unexpected listing path")?;
                ensure!(
                    !name.contains('/'),
                    "Server returned a nested entry at depth one"
                );
                name
            } else {
                if value != base {
                    continue;
                }
                value.rsplit('/').next().unwrap()
            };
            let props = response
                .children()
                .filter(|n| n.has_tag_name("propstat"))
                .find(|n| {
                    n.children().any(|c| {
                        c.has_tag_name("status") && c.text().is_some_and(|s| s.contains(" 200 "))
                    })
                })
                .context("Server did not provide WebDAV properties")?;
            let get = |tag: &str| {
                props
                    .descendants()
                    .find(|n| n.has_tag_name(tag))
                    .and_then(|n| n.text())
            };
            let kind = if props.descendants().any(|n| n.has_tag_name("collection")) {
                Kind::Folder
            } else {
                Kind::File
            };
            let size = if kind == Kind::File {
                get("getcontentlength")
                    .context("Missing WebDAV length")?
                    .parse()?
            } else {
                0
            };
            let modified = get("getlastmodified")
                .and_then(|s| chrono::DateTime::parse_from_rfc2822(s).ok())
                .map(Into::into);
            let mut entry = item(name.into(), kind, size, modified)?;
            entry.details.created = get("creationdate")
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .map(Into::into);
            entries.push(entry);
        }
        Ok(Some(entries))
    }
    pub async fn list(&self, path: &str) -> Result<Vec<Entry>> {
        self.props(path, true).await?.context("Folder not found")
    }
    pub async fn stat(&self, path: &str) -> Result<Option<Stamp>> {
        let Some(mut rows) = self.props(path, false).await? else {
            return Ok(None);
        };
        Ok(Some(stamp(rows.pop().context("Missing WebDAV metadata")?)))
    }
    pub async fn reader(&self, path: &str) -> Result<Reader> {
        let response = self.request("GET", path)?.send().await?;
        ensure!(
            response.status() == StatusCode::OK,
            "WebDAV download failed ({})",
            response.status()
        );
        Ok(Box::new(StreamReader::new(
            response.bytes_stream().map_err(std::io::Error::other),
        )))
    }
    pub async fn fill(
        &self,
        path: &str,
        input: &mut Reader,
        size: u64,
        progress: &Progress,
    ) -> Result<u64> {
        let (mut writer, reader) = tokio::io::duplex(128 * 1024);
        let upload = self
            .request("PUT", path)?
            .header("If-None-Match", "*")
            .header("Content-Length", size)
            .body(reqwest::Body::wrap_stream(ReaderStream::new(reader)));
        let send = async {
            let response = upload.send().await?;
            ensure!(
                response.status().is_success(),
                "WebDAV upload failed ({})",
                response.status()
            );
            Ok::<_, anyhow::Error>(())
        };
        let copy = async move { progress.stream(input, &mut writer).await };
        let (n, _) = tokio::try_join!(copy, send)?;
        Ok(n)
    }
    pub async fn mkdir(&self, path: &str) -> Result<()> {
        let response = self.request("MKCOL", &format!("{path}/"))?.send().await?;
        ensure!(
            response.status() == StatusCode::CREATED,
            "WebDAV could not create folder ({})",
            response.status()
        );
        Ok(())
    }
    pub async fn remove(&self, path: &str, folder: bool) -> Result<()> {
        // WebDAV DELETE is recursive by definition. Never issue it for a
        // collection where a concurrent create could delete unseen files.
        ensure!(
            !folder,
            "WebDAV does not provide non-recursive folder deletion."
        );
        let response = self.request("DELETE", path)?.send().await?;
        ensure!(
            matches!(response.status().as_u16(), 200 | 204),
            "WebDAV delete failed ({})",
            response.status()
        );
        Ok(())
    }
    pub async fn rename(&self, from: &str, to: &str, replace: bool) -> Result<()> {
        let response = self
            .request("MOVE", from)?
            .header("Destination", self.url(to).as_str())
            .header("Overwrite", if replace { "T" } else { "F" })
            .send()
            .await?;
        ensure!(
            matches!(response.status().as_u16(), 201 | 204),
            "WebDAV move failed ({})",
            response.status()
        );
        Ok(())
    }
}
