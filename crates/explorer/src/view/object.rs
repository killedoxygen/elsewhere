//! Which drawn object stands for a file.
use crate::Kind;
use gpui::{prelude::*, *};
use kit::{Icon, Palette, STRONG, row};

/// The object that stands for a file of this name and kind. `local` is whether it is on
/// this computer, whose folders are drawn in paper.
pub fn object_for(name: &str, kind: Kind, local: bool) -> Icon {
    match kind {
        Kind::Folder if local => return Icon::LocalFolder,
        Kind::Folder => return Icon::FolderObject,
        Kind::Link => return Icon::LinkObject,
        Kind::File => (),
        _ => return Icon::SpecialObject,
    }
    let extension = name
        .rsplit_once('.')
        .map(|(_, x)| x.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "jpg" | "png" | "gif" | "webp" | "jpeg" | "heic" | "svg" | "avif" => Icon::ImageObject,
        "mp4" | "mov" | "mkv" => Icon::VideoObject,
        "mp3" | "aac" | "flac" | "wav" => Icon::AudioObject,
        "sh" | "py" | "js" | "jsx" | "ts" | "tsx" | "go" | "cpp" | "rs" | "toml" | "html"
        | "json" | "yaml" | "yml" | "css" => Icon::CodeObject,
        "zip" | "tar" | "gz" | "xz" | "7z" | "bz2" => Icon::ArchiveObject,
        "pdf" => Icon::PdfObject,
        "csv" | "xls" | "xlsx" => Icon::TableObject,
        "log" | "txt" | "md" | "docx" | "rtf" => Icon::TextObject,
        _ => Icon::FileObject,
    }
}

#[derive(Clone)]
pub struct Opener {
    pub name: SharedString,
    pub icon: Option<std::sync::Arc<RenderImage>>,
}

impl Opener {
    pub fn logo(&self, size: f32, p: Palette) -> Div {
        let frame = row().size(px(size)).flex_none().justify_center();
        if let Some(icon) = &self.icon {
            frame.child(img(icon.clone()).size_full().object_fit(ObjectFit::Contain))
        } else {
            frame
                .rounded(px(size * 0.27))
                .bg(p.ink_2)
                .text_color(p.surface)
                .text_size(px(size * 0.68))
                .line_height(px(size))
                .font_weight(STRONG)
                .child(
                    self.name
                        .chars()
                        .next()
                        .unwrap_or('?')
                        .to_uppercase()
                        .to_string(),
                )
        }
    }

    pub(super) fn badge(&self, size: f32, look: &super::Look, selected: bool) -> Div {
        let p = look.palette;
        let ground = match (selected, look.active) {
            (false, _) => p.surface,
            (true, true) => p.selected,
            _ => p.selected_idle,
        };
        div()
            .absolute()
            .bottom(px(-size * 0.1))
            .right(px(-size * 0.35))
            .rounded(px(size * 0.34))
            .bg(ground)
            .p(px(1.))
            .child(self.logo(size, p))
    }
}
