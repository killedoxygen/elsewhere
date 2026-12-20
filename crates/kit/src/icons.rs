//! The glyph sheet drawn in `assets/icons.svg`, by name.
use gpui::{RenderImage, Rgba, img, prelude::*, px};
use std::{cell::RefCell, collections::HashMap, sync::Arc};

macro_rules! icons {
    ($($(#[$doc:meta])* $name:ident: $cell:expr,)+) => {
        /// Line glyphs take the ink they are given. Objects keep their own colours.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Icon {
            $($(#[$doc])* $name,)+
        }

        impl Icon {
            const fn cell(self) -> (u8, u8) {
                match self {
                    $(Self::$name => $cell,)+
                }
            }
        }
    };
}

// Column and row on the sheet. Two distinct treatments can share a cell.
icons! {
    Sidebar: (0, 0),
    Folder: (1, 0),
    Transfers: (2, 0),
    Home: (3, 0),
    Desktop: (4, 0),
    Downloads: (5, 0),
    Documents: (6, 0),
    Pictures: (7, 0),
    Drive: (8, 0),
    Host: (9, 0),
    Plus: (10, 0),
    Sliders: (11, 0),
    /// Two small chevrons, one up and one down: a choice among a few.
    Stepper: (0, 1),
    ChevronDown: (1, 1),
    Back: (2, 1),
    Forward: (3, 1),
    Up: (4, 1),
    Refresh: (5, 1),
    Search: (6, 1),
    NewFolder: (7, 1),
    More: (8, 1),
    Close: (9, 1),
    Check: (10, 1),
    ArrowRight: (11, 1),
    ArrowLeft: (0, 2),
    Swap: (1, 2),
    Laptop: (2, 2),
    Open: (3, 2),
    Warning: (4, 2),
    SortUp: (5, 2),
    SortDown: (6, 2),
    /// A small chevron pointing right: something that opens.
    ChevronRight: (7, 2),
    Eye: (8, 2),
    Copy: (9, 2),
    Rename: (10, 2),
    Trash: (11, 2),
    GoTo: (0, 3),
    Eject: (1, 3),
    Clipboard: (8, 3),
    Bookmark: (9, 3),
    SplitRight: (10, 3),
    Clock: (7, 3),
    Devices: (11, 3),
    Empty: (4, 3),
    LocalFolder: (0, 4),
    FolderObject: (0, 4),
    FileObject: (1, 4),
    TextObject: (2, 4),
    CodeObject: (3, 4),
    PdfObject: (4, 4),
    ImageObject: (5, 4),
    VideoObject: (6, 4),
    AudioObject: (7, 4),
    ArchiveObject: (8, 4),
    TableObject: (9, 4),
    LinkObject: (10, 4),
    SpecialObject: (11, 4),
}

/// GPUI uploads one BGRA frame per distinct glyph and ink. Keep those frames
/// alive across scrolls instead of decoding an image for every file row.
type Cache = HashMap<(Icon, u32), Arc<RenderImage>>;
thread_local! {
    static SHEET: image::RgbaImage = image::load_from_memory(include_bytes!("../assets/icons@2x.png")).expect("icon sheet").into_rgba8();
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
