pub mod pdf;

use crate::transfer::{Node, Pool};
use anyhow::Result;
use explorer::Kind;
use image::RgbaImage;
use tokio::io::AsyncReadExt;

const TEXT_LIMIT: u64 = 256 * 1024;
const IMAGE_LIMIT: u64 = 16 * 1024 * 1024;

pub enum Content {
    Text(String, bool),
    Picture(RgbaImage),
    Pdf(Box<pdf::Document>),
    LockedPdf(Box<pdf::Document>, bool),
    Details(String),
}

async fn read_prefix(file: &Node, pool: &Pool, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.reader(pool)
        .await?
        .take(limit)
        .read_to_end(&mut bytes)
        .await?;
    Ok(bytes)
}

pub async fn read(file: Node, pool: Pool) -> Result<Content> {
    let Some(meta) = file.stamp(&pool).await? else {
        return Ok(Content::Details("This file is no longer available.".into()));
    };
    if meta.kind != Kind::File {
        return Ok(Content::Details(
            match meta.kind {
                Kind::Folder => "Folder",
                Kind::Link => "Symbolic link",
                _ => "Special file",
            }
            .into(),
        ));
    }
    if file
        .name()
        .rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("pdf"))
    {
        return pdf::Document::open(file, pool, meta.size).await;
    }
    let image = is_picture(file.name());
    if image && meta.size > IMAGE_LIMIT {
        return Ok(Content::Details(
            "Images over 16 MB can be downloaded to open locally.".into(),
        ));
    }
    let limit = if image { IMAGE_LIMIT } else { TEXT_LIMIT + 1 };
    let mut data = read_prefix(&file, &pool, limit).await?;
    if data.starts_with(b"%PDF-") {
        return pdf::Document::open(file, pool, meta.size).await;
    }
    if image {
        return tokio::task::spawn_blocking(move || decode(data, 1800, 1800).map(Content::Picture))
            .await?;
    }
    if data.iter().take(16384).any(|b| *b == 0) {
        return Ok(Content::Details(
            "No quick preview for this file type.".into(),
        ));
    }
    let more = data.len() > TEXT_LIMIT as usize;
    data.truncate(TEXT_LIMIT as usize);
    Ok(Content::Text(
        String::from_utf8_lossy(&data).into_owned(),
        more,
    ))
}

pub fn is_picture(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| {
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "png" | "jpeg" | "jpg" | "webp" | "gif" | "bmp"
        )
    })
}

pub fn thumbnail_limit(file: &Node) -> u64 {
    if file.host().is_some() {
        2 * 1024 * 1024
    } else {
        24 * 1024 * 1024
    }
}

/// Only a visible image can request this read. Recheck the size and type
/// after the listing, and limit the stream in case the file keeps growing.
pub async fn thumbnail(file: &Node, pool: &Pool) -> Result<RgbaImage> {
    let limit = thumbnail_limit(file);
    anyhow::ensure!(
        is_picture(file.name()) && file.file(pool).await?.size <= limit,
        "Image unavailable"
    );
    let bytes = read_prefix(file, pool, limit + 1).await?;
    anyhow::ensure!(
        bytes.len() as u64 <= limit,
        "Image exceeds the thumbnail limit"
    );
    tokio::task::spawn_blocking(move || decode(bytes, 216, 138)).await?
}

fn decode(data: Vec<u8>, width: u32, height: u32) -> Result<RgbaImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12000);
    limits.max_image_height = Some(12000);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let im = reader.decode()?;
    let pixels = if im.width() > width || im.height() > height {
        im.thumbnail(width, height)
    } else {
        im
    }
    .to_rgba8();
    Ok(pixels)
}

/// A single backing string and its line starts. Views can retrieve just
/// the visible range even when the preview holds thousands of blank lines.
pub struct Lines {
    text: String,
    offsets: Vec<usize>,
}

impl From<String> for Lines {
    fn from(text: String) -> Self {
        let offsets = std::iter::once(0)
            .chain(
                text.match_indices('\n')
                    .map(|(i, _)| i + 1)
                    .filter(|&i| i < text.len()),
            )
            .collect();
        Self { text, offsets }
    }
}

impl Lines {
    pub fn count(&self) -> usize {
        self.offsets.len()
    }
    pub fn get(&self, index: usize) -> Option<&str> {
        let start = *self.offsets.get(index)?;
        let end = self
            .offsets
            .get(index + 1)
            .copied()
            .unwrap_or(self.text.len());
        Some(self.text[start..end].trim_end_matches(['\r', '\n']))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn line_numbers_survive_windows_endings_and_utf8() {
        let text = Lines::from(String::from("β\r\n\nhello\n"));
        assert_eq!(text.count(), 3);
        assert_eq!(text.get(0), Some("β"));
        assert_eq!(text.get(1), Some(""));
        assert_eq!(text.get(2), Some("hello"));
        assert_eq!(text.get(3), None);
    }

    #[tokio::test]
    async fn thumbnails_fit_the_row_and_reject_mislabelled_data() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let file = temp.path().join("photo.png");
        image::RgbaImage::new(432, 276).save(&file)?;
        let node = Node::Local(file.clone());
        assert_eq!(
            thumbnail(&node, &Pool::new()).await?.dimensions(),
            (216, 138)
        );
        std::fs::write(&file, b"plain text")?;
        assert!(thumbnail(&node, &Pool::new()).await.is_err());
        Ok(())
    }
}
