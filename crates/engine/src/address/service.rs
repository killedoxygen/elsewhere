//! A stable, password-free session address and a path relative to its root.
use super::Request;
use anyhow::{Context, Result, ensure};
use percent_encoding::percent_decode_str;
use url::{Host, Url};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Protocol {
    Ftp,
    Ftps,
    WebDav,
    S3,
}

impl Protocol {
    pub fn from_address(raw: &str) -> Option<Self> {
        match raw.split_once("://")?.0 {
            "ftp" => Some(Self::Ftp),
            "ftps" => Some(Self::Ftps),
            "webdav" | "webdavs" | "https" | "webdav+http" => Some(Self::WebDav),
            "s3" | "s3+https" | "s3+http" => Some(Self::S3),
            _ => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Ftp => "FTP",
            Self::Ftps => "Explicit FTPS",
            Self::WebDav => "WebDAV",
            Self::S3 => "S3",
        }
    }
    pub fn default_port(self, cleartext: bool) -> u16 {
        match self {
            Self::Ftp | Self::Ftps => 21,
            _ if cleartext => 80,
            _ => 443,
        }
    }
}

pub struct Address {
    pub protocol: Protocol,
    pub user: String,
    pub hostname: String,
    pub port: u16,
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
    pub cleartext: bool,
    pub session: String,
    pub path: String,
}

fn decode(input: &str) -> Result<String> {
    let s = percent_decode_str(input).decode_utf8()?.into_owned();
    ensure!(
        !s.chars().any(char::is_control),
        "Invalid character in server address"
    );
    Ok(s)
}

impl Address {
    pub fn parse(raw: &str) -> Result<Self> {
        let protocol = Protocol::from_address(raw).context("Unsupported protocol")?;
        ensure!(!raw.chars().any(char::is_control), "Invalid server address");
        let mut url = Url::parse(raw)?;
        ensure!(
            url.password().is_none(),
            "Enter the password in the sign-in window."
        );
        ensure!(url.fragment().is_none(), "Encode # in folder URLs.");
        let cleartext = matches!(url.scheme(), "ftp" | "webdav+http" | "s3+http");
        let user = decode(url.username())?;
        ensure!(
            !user.contains(':'),
            "Enter the password in the sign-in window."
        );
        let user = if user.is_empty() && matches!(protocol, Protocol::Ftp | Protocol::Ftps) {
            "anonymous".into()
        } else {
            user
        };
        let host = url.host().context("Enter a server name")?;
        let hostname = match host {
            Host::Ipv6(ip) => ip.to_string(),
            _ => host.to_string(),
        };
        let port = url.port().unwrap_or(protocol.default_port(cleartext));
        ensure!(port > 0, "Invalid port");
        let scheme = if cleartext { "http" } else { "https" };
        let mut endpoint = format!("{scheme}://{host}:{port}");
        let mut region = "us-east-1".to_string();
        if url.query().is_some() {
            ensure!(protocol == Protocol::S3, "Encode ? in folder URLs.");
            for (key, value) in url.query_pairs() {
                ensure!(
                    key == "region"
                        && !value.is_empty()
                        && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
                    "Expected ?region=us-east-1"
                );
                region = value.into_owned();
            }
        }
        let mut bucket = String::new();
        let mut path = decode(url.path())?;
        let mut prefix = String::new();
        if protocol == Protocol::S3 {
            ensure!(
                !user.is_empty(),
                "Use s3://ACCESS_KEY_ID@bucket/folder and enter the secret key separately."
            );
            if url.scheme() == "s3" {
                ensure!(
                    url.port().is_none(),
                    "Use s3+https://id@host:port/bucket for a custom endpoint."
                );
                bucket = hostname.clone();
                endpoint = format!("https://s3.{region}.amazonaws.com");
            } else {
                let (name, rest) = path
                    .trim_start_matches('/')
                    .split_once('/')
                    .unwrap_or((path.trim_start_matches('/'), ""));
                bucket = name.to_owned();
                prefix = format!("/{bucket}");
                path = format!("/{rest}");
            }
            ensure!(
                !matches!(bucket.as_str(), "" | "." | "..")
                    && bucket
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c)),
                "Enter the bucket name after the endpoint."
            );
        }
        if path.is_empty() {
            path = "/".into();
        }
        url.set_path(&prefix);
        let mut session = url.to_string();
        if session.ends_with('/') {
            session.pop();
        }
        if session.contains("/?") {
            session = session.replacen("/?", "?", 1)
        }
        Ok(Self {
            protocol,
            user,
            hostname,
            port,
            endpoint,
            bucket,
            region,
            cleartext,
            session,
            path,
        })
    }

    pub fn request(self) -> Request {
        Request::new(self.session, Some(self.path))
    }
}

pub fn format_address(host: &str, path: &str) -> String {
    if Protocol::from_address(host).is_some()
        && let Ok(mut url) = Url::parse(host)
    {
        let base = url.path().trim_end_matches('/');
        let path = format!(
            "{base}/{}",
            path.trim_start_matches('/').replace('%', "%25")
        );
        url.set_path(&path);
        return url.to_string();
    }
    let (login, address) = host.rfind('@').map_or(("", host), |i| host.split_at(i + 1));
    if address.parse::<std::net::Ipv6Addr>().is_ok() {
        return format!("{login}[{address}]:{path}");
    }
    format!("{host}:{path}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_round_trip_without_secrets() -> Result<()> {
        for address in [
            "sftp://a@[::1]/folder",
            "ftp://host/files",
            "ftps://a@[::1]:2222/back%20up",
            "webdavs://a%40team@host/files/a%23b",
            "s3://id@bucket/one?region=eu-central-1",
            "s3+https://id@host:9000/bucket/a%25b",
        ] {
            let r = Request::parse(address)?;
            assert_eq!(r, Request::parse(&r.address())?, "{address}");
        }
        for bad in [
            "ftp://a:p@host/",
            "s3://key:secret@bucket/",
            "webdavs://host/?password=x",
            "ftps://host/a%0d%0ab",
            "s3+https://key@host/",
        ] {
            assert!(Request::parse(bad).is_err(), "{bad}");
        }
        Ok(())
    }
}
