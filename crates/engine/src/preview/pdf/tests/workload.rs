//! Reproducible large-file workload. Each page has a separate stream at a
//! different file offset so a jump exercises both I/O and rasterization.
use super::*;

const PAGES: u32 = 2000;

fn scan() -> Result<Vec<u8>> {
    // A grayscale sheet with rows of varying ink density and scanner noise.
    let mut rng = fastrand::Rng::with_seed(42);
    let sheet = image::GrayImage::from_fn(2400, 3200, |x, y| {
        let ink = (140..2260).contains(&x)
            && (180..3020).contains(&y)
            && y % 55 < 28
            && x % 180 < 153
            && x % 19 < 14;
        image::Luma([if ink {
            rng.u8(15..95)
        } else {
            rng.u8(235..255)
        }])
    });
    let mut bytes = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 75).encode_image(&sheet)?;
    Ok(bytes)
}

fn plan() -> Result<Vec<u8>> {
    // 768 rooms with exterior walls, partitions, door swings and hatching.
    let mut bytes = vec![];
    for y in 0..24 {
        for x in 0..32 {
            writeln!(
                bytes,
                "q 1 0 0 1 {} {} cm 1 w 0 0 48 48 re S",
                x * 48,
                y * 48
            )?;
            writeln!(
                bytes,
                "0.5 w 24 0 m 24 10 l 24 18 m 24 48 l 0 24 m 48 24 l S"
            )?;
            writeln!(bytes, "0.25 w 24 10 m 32 10 l 32 14.42 28.42 18 24 18 c S")?;
            for i in 1..12 {
                writeln!(bytes, "0 {} m {} 24 l S", 24 + i * 2, i * 2)?;
            }
            writeln!(bytes, "Q")?;
        }
    }
    Ok(bytes)
}

fn write_book(path: &Path, stream: &[u8], scanned: bool) -> Result<()> {
    let (mut f, mut offsets) = header(path, PAGES, 4)?;
    let draw = "q 600 0 0 800 0 0 cm /Scan Do Q";
    offsets.push(f.stream_position()?);
    writeln!(
        f,
        "3 0 obj\n<< /Length {} >>\nstream\n{draw}\nendstream\nendobj",
        draw.len()
    )?;
    for i in 0..PAGES {
        offsets.push(f.stream_position()?);
        let object = 4 + PAGES + i;
        let page = if scanned {
            format!(
                "/MediaBox [0 0 600 800] /Resources << /XObject << /Scan {object} 0 R >> >> /Contents 3 0 R"
            )
        } else {
            format!("/MediaBox [0 0 1536 1152] /Resources <<>> /Contents {object} 0 R")
        };
        writeln!(
            f,
            "{} 0 obj\n<< /Type /Page /Parent 2 0 R {page} >>\nendobj",
            i + 4
        )?;
    }
    let dict = if scanned {
        "/Type /XObject /Subtype /Image /Width 2400 /Height 3200 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /DCTDecode"
    } else {
        ""
    };
    for _ in 0..PAGES {
        offsets.push(f.stream_position()?);
        writeln!(
            f,
            "{} 0 obj\n<< {dict} /Length {} >>\nstream",
            offsets.len(),
            stream.len()
        )?;
        f.write_all(stream)?;
        writeln!(f, "\nendstream\nendobj")?;
    }
    finish(f, offsets)
}

#[tokio::test]
#[ignore = "writes large synthetic PDFs, run separately for timing"]
async fn pdf_workload() -> Result<()> {
    for scanned in [true, false] {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("workload.pdf");
        let (name, stream) = if scanned {
            ("scan", scan()?)
        } else {
            ("plan", plan()?)
        };
        write_book(&path, &stream, scanned)?;
        let size = path.metadata()?.len();
        let start = std::time::Instant::now();
        let Content::Pdf(mut pdf) = read(Node::Local(path), Pool::new()).await? else {
            panic!("expected a PDF");
        };
        assert_eq!(pdf.pages(), PAGES);
        let mut bytes = pdf.store.data().source.fetched;
        let first = pdf.render(0).await?;
        let first_time = start.elapsed();
        bytes += pdf.store.data().source.fetched;
        let jump = std::time::Instant::now();
        let last = pdf.render(PAGES - 1).await?;
        let last_time = jump.elapsed();
        bytes += pdf.store.data().source.fetched;
        eprintln!(
            "{name}, {PAGES} pages, {size} bytes, first {first_time:?}, last {last_time:?}, {bytes} bytes fetched, {} bytes guest memory",
            pdf.memory.data_size(&pdf.store)
        );
        assert!(bytes < 8 * 1024 * 1024);
        assert!(first.buffer().pixels().filter(|p| p[0] < 200).count() > 50_000);
        assert_eq!(first.buffer(), last.buffer());
    }
    Ok(())
}
