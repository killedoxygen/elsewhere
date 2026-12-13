//! SFTP copy-data takes two handles belonging to a single subsystem.
use super::{File, Lane};
use anyhow::Result;
use russh_sftp::{
    client::error::Error,
    protocol::{OpenFlags, Packet, SftpHandle, StatusCode},
};

pub(super) const EXTENSION: &str = "copy-data";
const RANGE: u64 = 64 * 1024 * 1024;

impl Lane<'_> {
    pub async fn copy_to(
        &self,
        from: &str,
        temp: &str,
        size: u64,
        owned: &mut bool,
        acknowledge: impl Fn(u64) -> Result<()>,
    ) -> Result<()> {
        // Collect both replies even when one OPEN fails. In particular,
        // never abandon an exclusive create with unknown ownership.
        let (source, dest) = tokio::join!(
            File::open_file(&self.session, from, OpenFlags::READ),
            self.create(temp, owned)
        );
        let dest = dest?;
        let source = match source {
            Ok(file) => file,
            Err(error) => {
                if dest.close().await.is_ok() && self.session.raw.remove(temp).await.is_ok() {
                    *owned = false;
                }
                return Err(error.into());
            }
        };
        let result = async {
            let (raw, read) = source.request();
            let (_, write) = dest.request();
            // A zero length means copy through EOF. Always request a finite
            // range so a growing source cannot extend a reviewed copy.
            let mut offset = 0;
            while offset < size {
                let len = (size - offset).min(RANGE);
                let data = request(read, write, offset, len);
                match raw.extended(EXTENSION, data).await? {
                    Packet::Status(status) if status.status_code == StatusCode::Ok => {}
                    Packet::Status(status) => return Err(Error::Status(status).into()),
                    _ => return Err(Error::UnexpectedPacket.into()),
                }
                offset += len;
                acknowledge(len)?;
            }
            Ok(())
        }
        .await;
        let (written, closed) = tokio::join!(dest.finish(), source.close());
        result.and(written).and(closed)
    }
}

// draft-ietf-secsh-filexfer-extensions-00 §7. Handles are binary SSH strings.
fn request(read: &SftpHandle, write: &SftpHandle, offset: u64, length: u64) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(read.as_bytes().len() + write.as_bytes().len() + 32);
    fn endpoint(bytes: &mut Vec<u8>, handle: &SftpHandle, offset: u64) {
        bytes.extend_from_slice(&(handle.as_bytes().len() as u32).to_be_bytes());
        bytes.extend_from_slice(handle.as_bytes());
        bytes.extend_from_slice(&offset.to_be_bytes());
    }
    endpoint(&mut bytes, read, offset);
    bytes.extend_from_slice(&length.to_be_bytes());
    endpoint(&mut bytes, write, offset);
    bytes
}
