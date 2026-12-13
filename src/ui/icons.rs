//! The glyph sheet drawn in `assets/icons.svg`, by name.
use crate::files::Kind;
use gpui::{RenderImage, Rgba, img, prelude::*, px};
use std::{cell::RefCell, collections::HashMap, sync::Arc};

/// One glyph. Line glyphs take the ink they are given. Objects keep their own colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Sidebar,
    Folder,
    Transfers,
    Home,
    Desktop,
    Downloads,
    Documents,
    Pictures,
    Drive,
    Host,
    Plus,
    Sliders,
    ChevronDown,
    Back,
    Forward,
    Up,
    Refresh,
    Search,
    NewFolder,
    More,
    Close,
    Check,
    ArrowRight,
    ArrowLeft,
    Swap,
    Laptop,
    Open,
    Warning,
    SortUp,
    SortDown,
    Eye,
    Copy,
    Rename,
    Trash,
    GoTo,
    Eject,
    MarkHere,
    MarkThere,
    Clipboard,
    Bookmark,
    Clock,
    Devices,
    Empty,
    Crumb,
    LocalFolder,
    FolderObject,
    FileObject,
    TextObject,
    CodeObject,
    PdfObject,
    ImageObject,
    VideoObject,
    AudioObject,
    ArchiveObject,
    TableObject,
    LinkObject,
    SpecialObject,
}

impl Icon {
    /// Column and row of the glyph's cell on the sheet.
    const fn cell(self) -> (u8, u8) {
        match self {
            Self::Sidebar => (0, 0),
            Self::Folder => (1, 0),
            Self::Transfers => (2, 0),
            Self::Home => (3, 0),
            Self::Desktop => (4, 0),
            Self::Downloads => (5, 0),
            Self::Documents => (6, 0),
            Self::Pictures => (7, 0),
            Self::Drive => (8, 0),
            Self::Host => (9, 0),
            Self::Plus => (10, 0),
            Self::Sliders => (11, 0),
            Self::ChevronDown => (1, 1),
            Self::Back => (2, 1),
            Self::Forward => (3, 1),
            Self::Up => (4, 1),
            Self::Refresh => (5, 1),
            Self::Search => (6, 1),
            Self::NewFolder => (7, 1),
            Self::More => (8, 1),
            Self::Close => (9, 1),
            Self::Check => (10, 1),
            Self::ArrowRight => (11, 1),
            Self::ArrowLeft => (0, 2),
            Self::Swap => (1, 2),
            Self::Laptop => (2, 2),
            Self::Open => (3, 2),
            Self::Warning => (4, 2),
            Self::SortUp => (5, 2),
            Self::SortDown => (6, 2),
            Self::Eye => (8, 2),
            Self::Copy => (9, 2),
            Self::Rename => (10, 2),
            Self::Trash => (11, 2),
            Self::GoTo => (0, 3),
            Self::Eject => (1, 3),
            Self::MarkHere => (5, 3),
            Self::MarkThere => (6, 3),
            Self::Clipboard => (8, 3),
            Self::Bookmark => (9, 3),
            Self::Crumb => (7, 2),
            Self::Clock => (7, 3),
            Self::Devices => (11, 3),
            Self::Empty => (4, 3),
            Self::LocalFolder | Self::FolderObject => (0, 4),
            Self::FileObject => (1, 4),
            Self::TextObject => (2, 4),
            Self::CodeObject => (3, 4),
            Self::PdfObject => (4, 4),
            Self::ImageObject => (5, 4),
            Self::VideoObject => (6, 4),
            Self::AudioObject => (7, 4),
            Self::ArchiveObject => (8, 4),
            Self::TableObject => (9, 4),
            Self::LinkObject => (10, 4),
            Self::SpecialObject => (11, 4),
        }
    }

    /// The object that stands for a file of this name and kind.
    pub fn for_entry(name: &str, kind: Kind) -> Self {
        match kind {
            Kind::Folder => return Self::FolderObject,
            Kind::Link => return Self::LinkObject,
            Kind::File => (),
            _ => return Self::SpecialObject,
        }
        let extension = name
            .rsplit_once('.')
            .map(|(_, x)| x.to_ascii_lowercase())
            .unwrap_or_default();
        match extension.as_str() {
            "jpg" | "png" | "gif" | "webp" | "jpeg" | "heic" | "svg" | "avif" => Self::ImageObject,
            "mp4" | "mov" | "mkv" => Self::VideoObject,
            "mp3" | "aac" | "flac" | "wav" => Self::AudioObject,
            "sh" | "py" | "js" | "ts" | "go" | "cpp" | "rs" | "toml" | "html" | "json" | "yaml"
            | "yml" | "css" => Self::CodeObject,
            "zip" | "tar" | "gz" | "xz" | "7z" | "bz2" => Self::ArchiveObject,
            "pdf" => Self::PdfObject,
            "csv" | "xls" | "xlsx" => Self::TableObject,
            "log" | "txt" | "md" | "docx" | "rtf" => Self::TextObject,
            _ => Self::FileObject,
        }
    }
}

/// GPUI uploads one BGRA frame per distinct glyph and ink. Keep those frames
/// alive across scrolls instead of decoding an image for every file row.
type Cache = HashMap<(Icon, u32), Arc<RenderImage>>;
thread_local! {
    static SHEET: image::RgbaImage = image::load_from_memory(include_bytes!("../../assets/icons@2x.png")).expect("icon sheet").into_rgba8();
    static CACHE: RefCell<Cache> = RefCell::default();
}

pub fn image_frame(mut pixels: image::RgbaImage) -> Arc<RenderImage> {
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new([image::Frame::new(pixels)]))
}

pub fn glyph(icon: Icon, color: Rgba) -> gpui::Img {
    let image = CACHE.with_borrow_mut(|cache| {
        cache
            .entry((icon, color.into()))
            .or_insert_with(|| {
                let (x, y) = icon.cell();
                let mut pixels = SHEET.with(|s| {
                    image::imageops::crop_imm(s, u32::from(x) * 48, u32::from(y) * 48, 48, 48)
                        .to_image()
                });
                if icon == Icon::Devices {
                    // Tailscale's nine-dot grid, with the connected T picked out.
                    for (x, y, px) in pixels.enumerate_pixels_mut() {
                        let (x, y) = (x as f32 - 23.5, y as f32 - 23.5);
                        let (i, j) = ((x / 11.).round(), (y / 11.).round());
                        let alpha = (4.6 - (x - i * 11.).hypot(y - j * 11.)).clamp(0., 1.);
                        px[3] = if i.abs().max(j.abs()) > 1. {
                            0
                        } else {
                            (alpha
                                * if j == 0. || i == 0. && j == 1. {
                                    255.
                                } else {
                                    85.
                                }) as u8
                        };
                    }
                }
                if icon == Icon::LocalFolder {
                    // Same folded outline as the server, in warm paper stock.
                    for p in pixels.pixels_mut() {
                        let [r, g, b, a] = p.0;
                        let shade = (0.46 * f32::from(r) + 0.54 * f32::from(g)) as u8;
                        p.0 = [
                            shade.saturating_add(16),
                            shade.saturating_add(9),
                            shade.saturating_sub((r.saturating_sub(b)) / 9),
                            a,
                        ];
                    }
                }
                if y != 4 {
                    for p in pixels.pixels_mut() {
                        p.0 = [
                            (color.r * 255.) as u8,
                            (color.g * 255.) as u8,
                            (color.b * 255.) as u8,
                            (color.a * f32::from(p.0[3])) as u8,
                        ];
                    }
                }
                image_frame(pixels)
            })
            .clone()
    });
    img(image).size(px(24.)).flex_none()
}
pub fn object(icon: Icon) -> gpui::Img {
    glyph(icon, gpui::rgb(0xffffff))
}
