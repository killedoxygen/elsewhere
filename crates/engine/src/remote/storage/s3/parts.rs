//! Operations on a specific multipart upload. OpenDAL's streaming writer
//! owns its upload ID and cannot reattach to it after a process restart.
use super::*;
use http::{Method, Request};
use opendal::{
    reqsign_core::Signer,
    services::reqsign_aws_v4::{Credential, RequestSigner, StaticCredentialProvider},
};
use reqwest::{Client, Response, Url};
use sha2::{Digest, Sha256};
use std::time::Duration;

pub(super) struct Parts {
    endpoint: Url,
    signer: Signer<Credential>,
    client: Client,
    account: String,
    pub(super) recovery_dir: Option<std::path::PathBuf>,
}

impl Parts {
    pub fn new(a: &Address, secret: &str) -> Result<Self> {
        let mut endpoint = Url::parse(&a.endpoint)?;
        endpoint
            .path_segments_mut()
            .map_err(|_| anyhow::anyhow!("Invalid S3 endpoint"))?
            .clear()
            .push(&a.bucket);
        let signer = Signer::new(
            opendal::raw::reqsign_context(),
            StaticCredentialProvider::new(&a.user, secret),
            RequestSigner::new("s3", &a.region),
        );
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(90))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            endpoint,
            signer,
            client,
            account: a.user.clone(),
            recovery_dir: crate::store::directory()
                .ok()
                .map(|dir| dir.join("multipart")),
        })
    }

    pub fn key(&self, path: &str) -> String {
        let key = format!("{}\0{}\0{path}", self.endpoint, self.account);
        format!("{:x}", Sha256::digest(key.as_bytes()))
    }

    pub(super) async fn send(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        body: Vec<u8>,
        headers: http::HeaderMap,
    ) -> Result<Response> {
        let mut url = self.endpoint.clone();
        url.path_segments_mut()
            .unwrap()
            .extend(path.trim_start_matches('/').split('/'));
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let request = Request::builder().method(method).uri(url.as_str()).header(
            "x-amz-content-sha256",
            format!("{:x}", Sha256::digest(&body)),
        );
        let (mut parts, ()) = request.body(())?.into_parts();
        parts.headers.extend(headers);
        self.signer.sign(&mut parts, None).await?;
        Ok(self
            .client
            .request(parts.method, parts.uri.to_string())
            .headers(parts.headers)
            .body(body)
            .send()
            .await
            .map_err(reqwest::Error::without_url)?)
    }

    async fn request(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        body: Vec<u8>,
        finish: bool,
    ) -> Result<Response> {
        let mut headers = http::HeaderMap::new();
        if finish {
            headers.insert("If-None-Match", http::HeaderValue::from_static("*"));
            headers.insert(
                "Content-Type",
                http::HeaderValue::from_static("application/xml"),
            );
        }
        let res = self
            .send(method, path, query, body, headers)
            .await
            .context("S3 did not confirm the upload. Resume to check the saved parts.")?;
        if res.status() == http::StatusCode::NOT_FOUND {
            bail!(RestartRequired(
                "S3 no longer has the saved upload. Start over to upload the file again."
            ));
        }
        ensure!(
            res.status().is_success(),
            "S3 multipart request failed ({}). The destination was not replaced.",
            res.status()
        );
        Ok(res)
    }

    pub async fn begin(&self, path: &str) -> Result<String> {
        let res = self
            .request(Method::POST, path, &[("uploads", "")], vec![], false)
            .await?;
        let body = xml(res).await?;
        let document = roxmltree::Document::parse(&body)?;
        let id = document
            .root_element()
            .children()
            .find(|n| n.has_tag_name("UploadId"))
            .and_then(|n| n.text())
            .filter(|s| !s.is_empty())
            .context("S3 did not issue an upload ID")?;
        Ok(id.to_owned())
    }
    pub async fn put(&self, path: &str, id: &str, number: usize, data: Vec<u8>) -> Result<String> {
        let res = self
            .request(
                Method::PUT,
                path,
                &[("partNumber", &number.to_string()), ("uploadId", id)],
                data,
                false,
            )
            .await?;
        let tag = res
            .headers()
            .get("etag")
            .context("S3 did not confirm this part")?
            .to_str()?;
        ensure!(
            !tag.is_empty() && !tag.contains(['<', '>', '&']),
            "Invalid S3 part revision"
        );
        Ok(tag.to_string())
    }
    pub async fn complete<'a>(
        &self,
        path: &str,
        id: &str,
        tags: impl Iterator<Item = &'a str>,
    ) -> Result<()> {
        use std::fmt::Write;
        let mut body = String::from("<CompleteMultipartUpload>");
        for (i, tag) in tags.enumerate() {
            ensure!(
                !tag.contains(['<', '>', '&']),
                "Invalid saved S3 part revision"
            );
            write!(
                body,
                "<Part><PartNumber>{}</PartNumber><ETag>{tag}</ETag></Part>",
                i + 1
            )?;
        }
        body.push_str("</CompleteMultipartUpload>");
        let res = self
            .request(
                Method::POST,
                path,
                &[("uploadId", id)],
                body.into_bytes(),
                true,
            )
            .await?;
        // Completion can return HTTP 200 with an Error element.
        let body = xml(res).await?;
        let doc = roxmltree::Document::parse(body.trim())?;
        ensure!(
            doc.root_element()
                .has_tag_name("CompleteMultipartUploadResult")
                && doc
                    .root_element()
                    .children()
                    .any(|e| e.has_tag_name("ETag")),
            "S3 did not assemble the saved parts. The destination was left untouched."
        );
        Ok(())
    }
    pub async fn abort(&self, path: &str, id: &str) -> Result<()> {
        self.request(Method::DELETE, path, &[("uploadId", id)], vec![], false)
            .await?;
        Ok(())
    }
}

async fn xml(mut res: Response) -> Result<String> {
    let mut body = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(reqwest::Error::without_url)? {
        ensure!(
            body.len() + chunk.len() <= 1024 * 1024,
            "S3 response is too large"
        );
        body.extend_from_slice(&chunk);
    }
    Ok(String::from_utf8(body)?)
}
