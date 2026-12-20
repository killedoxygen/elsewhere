//! Which drawn object stands for a file.
use crate::Kind;
use kit::Icon;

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
