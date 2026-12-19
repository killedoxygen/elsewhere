use super::*;
use rustls_platform_verifier::BuilderVerifierExt;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use suppaftp::{
    list::ListParser,
    tokio::{AsyncRustlsConnector, AsyncRustlsFtpStream},
    tokio_rustls::{TlsConnector, rustls},
    types::FileType,
};
use tokio::{io::AsyncReadExt, sync::Mutex, time::timeout};
use zeroize::Zeroizing;

type Client = AsyncRustlsFtpStream;
type Idle = Arc<Mutex<Vec<(Client, Instant)>>>;
const IO_WAIT: Duration = Duration::from_secs(60);

async fn command<T>(
    op: impl Future<Output = Result<T, suppaftp::FtpError>>,
) -> Result<T, suppaftp::FtpError> {
    timeout(IO_WAIT, op).await.unwrap_or_else(|_| {
        Err(suppaftp::FtpError::ConnectionError(
            std::io::ErrorKind::TimedOut.into(),
        ))
    })
}

fn metadata(file: &suppaftp::list::File, name: &str) -> Result<Entry> {
    let kind = if file.is_symlink() {
        Kind::Link
    } else if file.is_directory() {
        Kind::Folder
    } else if file.is_file() {
        Kind::File
    } else {
        Kind::Other
    };
    let mut entry = item(
        name.to_owned(),
        kind,
        file.size() as u64,
        Some(file.modified()),
    )?;
    entry.details.owner = file.uid();
    entry.details.group = file.gid();
    entry.target = file.symlink().map(|p| p.to_string_lossy().into_owned());
    Ok(entry)
}

fn listing_entry(line: &str, machine: bool) -> Result<Option<Entry>> {
    let file = if machine {
        if line.split_once("; ").is_some_and(|(facts, _)| {
            facts
                .split(';')
                .any(|f| f.eq_ignore_ascii_case("type=cdir") || f.eq_ignore_ascii_case("type=pdir"))
        }) {
            return Ok(None);
        }
        ListParser::parse_mlsd(line)
    } else {
        ListParser::parse_posix(line).or_else(|_| ListParser::parse_dos(line))
    }
    .context("Could not parse an FTP listing")?;
    if matches!(file.name(), "." | "..") {
        return Ok(None);
    }
    metadata(&file, file.name()).map(Some)
}

async fn recycle(idle: &Idle, c: Client) {
    let mut list = idle.lock().await;
    if list.len() < 3 {
        list.push((c, Instant::now()))
    }
}
pub(super) struct Ftp {
    host: String,
    port: u16,
    secure: bool,
    user: String,
    password: Zeroizing<String>,
    idle: Idle,
}

impl Ftp {
    fn tls_config(&self) -> Result<rustls::ClientConfig> {
        let builder = rustls::ClientConfig::builder_with_provider(
            rustls::crypto::aws_lc_rs::default_provider().into(),
        )
        .with_safe_default_protocol_versions()?;
        // Apple trust evaluation ignores SSL_CERT_FILE. Give only the loopback
        // fixture its extra anchor, without installing anything in the keychain.
        #[cfg(all(test, target_os = "macos"))]
        if self.host == "127.0.0.1"
            && let Some(path) = std::env::var_os("ELSEWHERE_TEST_ROOT_DER")
        {
            let root = rustls::pki_types::CertificateDer::from(std::fs::read(path)?);
            let verifier = rustls_platform_verifier::Verifier::new_with_extra_roots(
                [root],
                builder.crypto_provider().clone(),
            )?;
            return Ok(builder
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(verifier))
                .with_no_client_auth());
        }
        Ok(builder.with_platform_verifier()?.with_no_client_auth())
    }

    pub async fn connect(a: &Address, password: &str) -> Result<(Self, String)> {
        ensure!(
            !password.contains(['\n', '\r', '\0']),
            "Invalid FTP password."
        );
        let f = Self {
            host: a.hostname.clone(),
            port: a.port,
            secure: a.protocol == Protocol::Ftps,
            user: a.user.clone(),
            password: password.to_owned().into(),
            idle: Idle::default(),
        };
        let mut conn = f.client().await?;
        let home = command(conn.pwd()).await?;
        recycle(&f.idle, conn).await;
        Ok((f, home))
    }

    async fn client(&self) -> Result<Client> {
        timeout(Duration::from_secs(25), async {
            let existing = self.idle.lock().await.pop();
            if let Some((mut c, last)) = existing
                && (last.elapsed() < Duration::from_secs(3) || c.noop().await.is_ok())
            {
                return Ok(c);
            }
            let mut c = Client::connect((self.host.as_str(), self.port)).await?;
            if self.secure {
                let tls =
                    AsyncRustlsConnector::from(TlsConnector::from(Arc::new(self.tls_config()?)));
                c = c.into_secure(tls, &self.host).await?;
            }
            c.set_passive_nat_workaround(true);
            if self.host.contains(':') {
                c.set_mode(suppaftp::types::Mode::ExtendedPassive)
            }
            c.login(self.user.as_str(), self.password.as_str()).await?;
            c.transfer_type(FileType::Binary).await?;
            Ok(c)
        })
        .await
        .context("FTP connection timed out")?
    }

    pub async fn list(&self, path: &str) -> Result<Vec<Entry>> {
        let mut c = self.client().await?;
        let (lines, machine) = match command(c.mlsd(Some(path))).await {
            Ok(lines) => (lines, true),
            Err(suppaftp::FtpError::UnexpectedResponse(r))
                if matches!(r.status as u32, 500 | 501 | 502 | 504) =>
            {
                (command(c.list(Some(path))).await?, false)
            }
            Err(e) => return Err(e.into()),
        };
        recycle(&self.idle, c).await;
        let mut entries = Vec::with_capacity(lines.len());
        for line in lines {
            if let Some(entry) = listing_entry(&line, machine)? {
                entries.push(entry);
            }
        }
        Ok(entries)
    }
    pub async fn stat(&self, path: &str) -> Result<Option<Stamp>> {
        let (parent, name) = path.rsplit_once('/').context("Invalid FTP path")?;
        let mut c = self.client().await?;
        match command(c.mlst(Some(path))).await {
            Ok(line) => {
                let file = ListParser::parse_mlst(&line).context("Could not parse FTP metadata")?;
                let entry = metadata(&file, name)?;
                recycle(&self.idle, c).await;
                return Ok(Some(Stamp::from_entry(&entry)));
            }
            // 550 can mean either missing or inaccessible. Check the listing
            // before deciding that a new file can be created.
            Err(suppaftp::FtpError::UnexpectedResponse(r))
                if matches!(r.status as u32, 500 | 501 | 502 | 504 | 550) =>
            {
                recycle(&self.idle, c).await;
            }
            Err(e) => return Err(e.into()),
        }
        Ok(self
            .list(if parent.is_empty() { "/" } else { parent })
            .await?
            .iter()
            .find(|f| f.name == name)
            .map(Stamp::from_entry))
    }
    pub async fn reader(&self, path: &str) -> Result<Reader> {
        let mut c = self.client().await?;
        let data = command(c.retr_as_stream(path)).await?;
        // Keep the control channel alive until the final transfer acknowledgement.
        let chunks = futures_util::stream::try_unfold(
            (c, data, self.idle.clone()),
            |(client, mut stream, idle)| async move {
                let mut bytes = vec![0; 128 * 1024];
                let n = timeout(IO_WAIT, stream.read(&mut bytes))
                    .await
                    .map_err(|_| std::io::ErrorKind::TimedOut)??;
                if n == 0 {
                    command(stream.finish())
                        .await
                        .map_err(std::io::Error::other)?;
                    recycle(&idle, client).await;
                    return Ok::<_, std::io::Error>(None);
                }
                bytes.truncate(n);
                Ok(Some((
                    tokio_util::bytes::Bytes::from(bytes),
                    (client, stream, idle),
                )))
            },
        );
        Ok(Box::new(tokio_util::io::StreamReader::new(Box::pin(
            chunks,
        ))))
    }
    pub async fn fill(
        &self,
        path: &str,
        input: &mut Reader,
        pos: u64,
        progress: &Progress,
        owned: &mut bool,
    ) -> Result<u64> {
        let mut c = self.client().await?;
        if pos > 0 {
            command(c.resume_transfer(pos as usize)).await?;
        }
        let mut data = command(c.put_with_stream(path)).await?;
        *owned = true;
        let n = progress.stream(input, &mut data).await?;
        command(data.finish()).await?;
        recycle(&self.idle, c).await;
        Ok(pos + n)
    }
    pub async fn mkdir(&self, path: &str) -> Result<()> {
        let mut c = self.client().await?;
        command(c.mkdir(path)).await?;
        recycle(&self.idle, c).await;
        Ok(())
    }
    pub async fn remove(&self, path: &str, folder: bool) -> Result<()> {
        let mut c = self.client().await?;
        if folder {
            command(c.rmdir(path)).await?
        } else {
            command(c.rm(path)).await?
        }
        recycle(&self.idle, c).await;
        Ok(())
    }
    pub async fn rename(&self, from: &str, to: &str, replace: bool) -> Result<()> {
        // Never delete a destination to emulate overwrite on servers that
        // reject RNTO. The existing file must survive a failed rename.
        let mut c = self.client().await?;
        command(c.rename(from, to)).await.context(if replace {
            "Server declined the replacement. Choose Keep both."
        } else {
            "Server declined rename."
        })?;
        recycle(&self.idle, c).await;
        Ok(())
    }
}

#[test]
fn listing_formats_distinguish_directories_from_parent_markers() -> Result<()> {
    assert!(listing_entry("size=0;Type=PDir; parent", true)?.is_none());
    assert_eq!(
        listing_entry("type=file; .note", true)?.unwrap().name,
        ".note"
    );
    for line in [
        "drwxr-xr-x 1 5 6 7 Nov 5 2018 docs",
        "04-08-14  03:09PM  <DIR> docs",
    ] {
        assert_eq!(listing_entry(line, false)?.unwrap().kind, Kind::Folder);
    }
    Ok(())
}
