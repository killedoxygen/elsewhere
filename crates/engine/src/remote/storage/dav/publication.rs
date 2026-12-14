//! Hold a short, exclusive WebDAV write lock only for the final replacement.
//! A tagged If list binds both conditions to the destination of MOVE.
use super::*;

const LOCK: &str = r#"<D:lockinfo xmlns:D="DAV:"><D:lockscope><D:exclusive/></D:lockscope><D:locktype><D:write/></D:locktype></D:lockinfo>"#;
const CHANGED: &str = "The WebDAV file changed. Review it before replacing.";

impl Dav {
    pub async fn revision(&self, path: &str) -> Result<String> {
        let res = self.request("HEAD", path)?.send().await?;
        ensure!(res.status() == StatusCode::OK, "{CHANGED}");
        let tag = res
            .headers()
            .get("ETag")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        ensure!(
            tag.len() >= 2
                && tag.starts_with('"')
                && tag.ends_with('"')
                && !tag[1..tag.len() - 1].contains('"'),
            "This server did not supply a strong revision. Choose Keep both."
        );
        Ok(tag.to_owned())
    }

    async fn lock(&self, path: &str, tag: &str) -> Result<String> {
        let res = self
            .request("LOCK", path)?
            .header("Depth", "0")
            .header("Timeout", "Second-120")
            .header("If-Match", tag)
            .header("Content-Type", "application/xml; charset=utf-8")
            .body(LOCK)
            .send()
            .await?;
        match res.status() {
            StatusCode::OK => (),
            StatusCode::LOCKED => bail!(
                "Another editor has locked this file. Retry after they finish or choose Keep both."
            ),
            StatusCode::PRECONDITION_FAILED | StatusCode::NOT_FOUND => bail!(CHANGED),
            status => bail!("Cannot lock the WebDAV destination ({status}). Choose Keep both."),
        }
        let value = res
            .headers()
            .get("Lock-Token")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        ensure!(
            value.len() > 2
                && value.starts_with('<')
                && value.ends_with('>')
                && !value[1..value.len() - 1].contains(['<', '>', ' ']),
            "The server did not confirm the write lock."
        );
        Ok(value.to_owned())
    }

    pub async fn rename(&self, from: &str, to: &str, target: &Revision) -> Result<()> {
        let request = self
            .request("MOVE", from)?
            .header("Destination", self.url(to).as_str());
        match target {
            Revision::Missing => send(request.header("Overwrite", "F")).await,
            Revision::Entity(tag) => {
                let token = self.lock(to, tag).await?;
                let result = async {
                    ensure!(&self.revision(to).await? == tag, "{CHANGED}");
                    let condition = format!("<{}> ({token} [{tag}])", self.url(to));
                    send(request.header("Overwrite", "T").header("If", condition)).await
                }
                .await;
                // MOVE can remove the destination lock. An UNLOCK failure
                // must never turn a known successful MOVE into a second write.
                let _ = self
                    .request("UNLOCK", to)?
                    .header("Lock-Token", token)
                    .timeout(Duration::from_secs(5))
                    .send()
                    .await;
                result
            }
            _ => bail!("Cannot replace a WebDAV file without a revision"),
        }
    }
}

async fn send(request: RequestBuilder) -> Result<()> {
    let response = request
        .send()
        .await
        .context("WebDAV did not confirm the move. Resume to check the destination.")?;
    match response.status() {
        StatusCode::CREATED | StatusCode::NO_CONTENT => Ok(()),
        StatusCode::LOCKED => bail!("The destination is locked. Retry when it is available."),
        StatusCode::PRECONDITION_FAILED => bail!(CHANGED),
        StatusCode::INSUFFICIENT_STORAGE => {
            bail!("The server is out of space. Free up space and retry.")
        }
        status => bail!("WebDAV move failed ({status})"),
    }
}
