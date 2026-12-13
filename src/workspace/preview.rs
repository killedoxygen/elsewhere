use crate::{
    files::Kind,
    transfer::{Node, Pool},
};
use anyhow::Result;
use eframe::egui::ColorImage;
use tokio::io::AsyncReadExt;

const TEXT_LIMIT: u64 = 256 * 1024;
const IMAGE_LIMIT: u64 = 16 * 1024 * 1024;

pub enum Content {
    Text(String, bool),
    Picture(ColorImage),
    Details(String),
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
    let image = matches!(
        file.name()
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "png" | "jpeg" | "jpg" | "webp" | "gif" | "bmp"
    );
    if image && meta.size > IMAGE_LIMIT {
        return Ok(Content::Details(
            "Images over 16 MB can be downloaded to open locally.".into(),
        ));
    }
    let mut data = vec![];
    file.reader(&pool)
        .await?
        .take(if image { IMAGE_LIMIT } else { TEXT_LIMIT + 1 })
        .read_to_end(&mut data)
        .await?;
    if image {
        return tokio::task::spawn_blocking(move || decode(data)).await?;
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
fn decode(data: Vec<u8>) -> Result<Content> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12000);
    limits.max_image_height = Some(12000);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let im = reader.decode()?;
    let pixels = if im.width().max(im.height()) > 1800 {
        im.thumbnail(1800, 1800)
    } else {
        im
    }
    .to_rgba8();
    Ok(Content::Picture(ColorImage::from_rgba_unmultiplied(
        [pixels.width() as usize, pixels.height() as usize],
        pixels.as_raw(),
    )))
}
