//! The glyph sheet drawn in `assets/icons.svg`, by name.
use crate::files::Kind;
use eframe::egui::*;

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
    Clock,
    Clipboard,
    Bookmark,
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
            Self::Clock => (7, 3),
            Self::Clipboard => (8, 3),
            Self::Bookmark => (9, 3),
            Self::FolderObject => (0, 4),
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

/// Side of one cell. The glyph itself is drawn 20 points wide inside it.
pub const CELL: f32 = 24.;
const COLUMNS: f32 = 12.;
const ROWS: f32 = 5.;

/// The sheet rendered for this display. Only requested scales reach the GPU.
fn sheet(ctx: &Context, scale: f32) -> TextureHandle {
    let (level, png): (u8, &[u8]) = if scale <= 1.01 {
        (0, include_bytes!("../../assets/icons.png"))
    } else if scale <= 1.26 {
        (1, include_bytes!("../../assets/icons@1.25x.png"))
    } else if scale <= 1.51 {
        (2, include_bytes!("../../assets/icons@1.5x.png"))
    } else {
        (3, include_bytes!("../../assets/icons@2x.png"))
    };
    let id = Id::unique("glyph sheet").with(level);
    if let Some(texture) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return texture;
    }
    let image = eframe::icon_data::from_png_bytes(png).expect("bundled glyphs");
    let texture = ctx.load_texture(
        format!("glyphs-{level}"),
        ColorImage::from_rgba_unmultiplied(
            [image.width as usize, image.height as usize],
            &image.rgba,
        ),
        TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

fn sprite(ui: &Ui, center: Pos2, icon: Icon, tint: Color32) {
    let ppp = ui.ctx().pixels_per_point();
    let (column, row) = icon.cell();
    // Whole pixels keep the one-to-one sheet crisp.
    let min = ((center.to_vec2() - Vec2::splat(CELL / 2.)) * ppp).round() / ppp;
    ui.painter().image(
        sheet(ui.ctx(), ppp).id(),
        Rect::from_min_size(min.to_pos2(), Vec2::splat(CELL)),
        Rect::from_min_size(
            pos2(f32::from(column) / COLUMNS, f32::from(row) / ROWS),
            vec2(1. / COLUMNS, 1. / ROWS),
        ),
        tint,
    );
}

/// Draws a line glyph in the given ink.
pub fn paint(ui: &Ui, center: Pos2, icon: Icon, ink: Color32) {
    sprite(ui, center, icon, ink);
}

/// Draws an object in its own colours.
pub fn paint_object(ui: &Ui, center: Pos2, icon: Icon, opacity: f32) {
    sprite(ui, center, icon, Color32::WHITE.gamma_multiply(opacity));
}
