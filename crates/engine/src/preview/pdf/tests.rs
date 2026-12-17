mod workload;
use super::*;
use crate::preview::{Content, read};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;

// A real cross-reference table with an unused, sparse stream. A sequential
// reader would have to download the whole gap to reach the page tree.
pub(crate) fn fixture(path: &Path, count: u32, gap: i64) -> Result<()> {
    let (mut f, mut offsets) = header(path, count, 6)?;
    for color in ["1 0 0", "0 0 1"] {
        offsets.push(f.stream_position()?);
        let stream = format!("{color} rg 0 0 200 300 re f\n");
        writeln!(
            f,
            "{} 0 obj\n<< /Length {} >>\nstream\n{stream}endstream\nendobj",
            offsets.len(),
            stream.len()
        )?;
    }
    offsets.push(f.stream_position()?);
    writeln!(f, "5 0 obj\n<< /Length {gap} >>\nstream")?;
    f.seek(SeekFrom::Current(gap))?;
    writeln!(f, "\nendstream\nendobj")?;
    for page in 0..count {
        offsets.push(f.stream_position()?);
        writeln!(
            f,
            "{} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Resources <<>> /Contents {} 0 R >>\nendobj",
            page + 6,
            3 + page % 2
        )?;
    }
    finish(f, offsets)
}

fn header(path: &Path, count: u32, first_page: u32) -> Result<(std::fs::File, Vec<u64>)> {
    let mut f = std::fs::File::create(path)?;
    writeln!(f, "%PDF-1.7")?;
    let mut offsets = vec![f.stream_position()?];
    writeln!(f, "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj")?;
    offsets.push(f.stream_position()?);
    write!(f, "2 0 obj\n<< /Type /Pages /Count {count} /Kids [")?;
    for page in 0..count {
        write!(f, "{} 0 R ", page + first_page)?;
    }
    writeln!(f, "] >>\nendobj")?;
    Ok((f, offsets))
}

fn finish(mut f: std::fs::File, offsets: Vec<u64>) -> Result<()> {
    let xref = f.stream_position()?;
    let size = offsets.len() + 1;
    writeln!(f, "xref\n0 {size}\n0000000000 65535 f ")?;
    for offset in offsets {
        writeln!(f, "{offset:010} 00000 n ")?;
    }
    writeln!(
        f,
        "trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
    )?;
    Ok(())
}

async fn check(file: Node, pool: Pool) -> Result<()> {
    let start = std::time::Instant::now();
    let Content::Pdf(mut pdf) = read(file, pool).await? else {
        panic!("expected PDF")
    };
    assert_eq!(pdf.pages(), 5000);
    let mut bytes = pdf.store.data().source.fetched;
    let first = pdf.render(0).await?;
    bytes += pdf.store.data().source.fetched;
    assert_eq!(first.buffer().dimensions(), (1024, 1536));
    assert_eq!(first.buffer()[(512, 768)].0, [0, 0, 255, 255]);
    let first_time = start.elapsed();
    let last = pdf.render(4999).await?;
    bytes += pdf.store.data().source.fetched;
    assert_eq!(last.buffer()[(512, 768)].0, [255, 0, 0, 255]);
    eprintln!(
        "first {first_time:?}, last {:?}, {bytes} bytes fetched",
        start.elapsed() - first_time
    );
    assert!(bytes < 2 * 1024 * 1024);
    assert!(pdf.render(5000).await.is_err());
    Ok(())
}

#[tokio::test]
async fn large_pdf_random_access() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("large.PdF");
    fixture(&path, 5000, 64 * 1024 * 1024)?;
    check(Node::Local(path), Pool::new()).await
}

#[tokio::test]
#[ignore = "requires openssh-sftp-server"]
async fn openssh_pdf_random_access() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("large.pdf");
    fixture(&path, 5000, 64 * 1024 * 1024)?;
    let server =
        std::env::var_os("SFTP_SERVER").unwrap_or_else(|| "/usr/lib/openssh/sftp-server".into());
    let (remote, _exit) =
        crate::remote::Remote::start(tokio::process::Command::new(server)).await?;
    check(
        Node::Remote("fixture".into(), path.to_string_lossy().into_owned()),
        Pool::from([("fixture".into(), std::sync::Arc::new(remote))]),
    )
    .await
}

#[tokio::test]
async fn bad_pdf_is_not_opened_as_text() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("broken.pdf");
    for bytes in ["", "not a pdf", "%PDF-1.7\ntruncated"] {
        std::fs::write(&path, bytes)?;
        assert!(read(Node::Local(path.clone()), Pool::new()).await.is_err());
    }
    Ok(())
}

#[tokio::test]
async fn unlocked_document_survives_a_missing_page() -> Result<()> {
    // AES-256 fixture with two solid colour pages and a null page between them.
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("locked.pdf");
    std::fs::write(&path, include_bytes!("fixtures/locked.pdf"))?;
    let Content::LockedPdf(pdf, false) = read(Node::Local(path), Pool::new()).await? else {
        panic!("expected a password prompt");
    };
    let Content::LockedPdf(pdf, true) = pdf.unlock(String::from("incorrect").into()).await? else {
        panic!("expected a retry");
    };
    let Content::Pdf(mut pdf) = pdf.unlock(String::from("fixture").into()).await? else {
        panic!("expected an unlocked PDF");
    };
    assert!(!pdf.can_restart());
    assert_eq!(pdf.pages(), 3);
    assert_eq!(
        pdf.render(0).await?.buffer()[(100, 100)].0,
        [0, 0, 255, 255]
    );
    assert!(pdf.render(1).await.is_err());
    assert!(!pdf.interrupted());
    assert_eq!(
        pdf.render(2).await?.buffer()[(100, 100)].0,
        [255, 0, 0, 255]
    );
    Ok(())
}

#[tokio::test]
async fn extensionless_pdf_recovers_from_an_interrupted_render() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("document");
    fixture(&path, 2, 0)?;
    let Content::Pdf(mut pdf) = read(Node::Local(path), Pool::new()).await? else {
        panic!("expected PDF");
    };
    pdf.store.set_fuel(1)?;
    assert!(pdf.rasterize(0).await.is_err());
    assert!(pdf.interrupted());
    let mut fresh = pdf.restart().await?;
    assert_eq!(
        fresh.render(1).await?.buffer()[(100, 100)].0,
        [255, 0, 0, 255]
    );
    assert!(fresh.memory.grow(&mut fresh.store, 4096).is_err());
    Ok(())
}

#[tokio::test]
async fn invalid_ranges_and_oversized_sources_are_rejected() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("example.pdf");
    std::fs::write(&path, b"0123456789")?;
    let file = Node::Local(path);
    let mut source = Source::open(file.clone(), Pool::new(), 10).await?;
    assert!(source.read(9, &mut [0; 2]).await.is_err());
    assert!(source.read(u64::MAX, &mut [0; 2]).await.is_err());
    assert_eq!(source.fetched, 0);
    assert!(
        Document::open(file, Pool::new(), u32::MAX as u64 + 1)
            .await
            .is_err()
    );
    Ok(())
}
