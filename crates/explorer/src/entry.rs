//! One thing in a folder, as much as a listing says about it.
use std::time::SystemTime;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Folder,
    File,
    Link,
    Other,
}

/// Optional facts from a listing. Missing metadata stays unknown. In
/// particular a server error is not evidence that a link is broken.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Details {
    /// Device and inode, when one directory entry uniquely identifies the file.
    pub file_id: Option<(u64, u64)>,
    pub owner: Option<u32>,
    pub group: Option<u32>,
    pub created: Option<SystemTime>,
    pub target_exists: Option<bool>,
    pub readable: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub hidden: bool,
    /// Where a link leads, when that was cheap to find out. Shown, never followed.
    pub target: Option<String>,
    /// The nine permission bits, where the place has them.
    pub permissions: Option<u32>,
    pub details: Details,
}

impl Entry {
    /// A named entry with no extra metadata. Dotfiles start out hidden.
    pub fn new(name: impl Into<String>, kind: Kind) -> Self {
        let name = name.into();
        Self {
            hidden: name.starts_with('.'),
            name,
            kind,
            size: 0,
            modified: None,
            target: None,
            permissions: None,
            details: Details::default(),
        }
    }

    /// What follows the last dot of a file's name, in lower case. Folders have none.
    pub fn extension(&self) -> String {
        if self.kind != Kind::File {
            return String::new();
        }
        match self.name.rsplit_once('.') {
            Some((stem, extension)) if !stem.is_empty() => extension.to_lowercase(),
            _ => String::new(),
        }
    }

    /// What kind of thing this is, in a word or two.
    pub fn kind_label(&self) -> String {
        match self.kind {
            Kind::Folder => return "Folder".into(),
            Kind::Link => return "Link".into(),
            Kind::Other => return "Special file".into(),
            Kind::File => (),
        }
        let extension = self.extension();
        let known = match extension.as_str() {
            "jpg" | "jpeg" => "JPEG picture",
            "png" => "PNG picture",
            "gif" => "GIF picture",
            "webp" => "WebP picture",
            "svg" => "SVG drawing",
            "heic" | "avif" => "Picture",
            "mp4" | "mov" | "mkv" => "Video",
            "mp3" | "aac" | "flac" | "wav" => "Sound",
            "pdf" => "PDF",
            "zip" | "tar" | "gz" | "xz" | "7z" | "bz2" => "Archive",
            "csv" => "CSV table",
            "xls" | "xlsx" => "Spreadsheet",
            "md" => "Markdown",
            "txt" => "Text",
            "log" => "Log",
            "html" => "HTML",
            "css" => "CSS",
            "js" => "JavaScript",
            "ts" | "tsx" => "TypeScript",
            "json" => "JSON",
            "toml" => "TOML",
            "yaml" | "yml" => "YAML",
            "rs" => "Rust",
            "py" => "Python",
            "go" => "Go",
            "sh" => "Shell script",
            "" => "File",
            _ => return format!("{} file", extension.to_uppercase()),
        };
        known.into()
    }

    /// The permission bits as `ls` writes them, such as `rw-r--r--`.
    pub fn permission_text(&self) -> Option<String> {
        let bits = self.permissions?;
        Some(
            (0..9)
                .map(|i| {
                    if bits & (0o400 >> i) == 0 {
                        '-'
                    } else {
                        ['r', 'w', 'x'][i % 3]
                    }
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_permissions_read_as_words() {
        let mut entry = Entry {
            permissions: Some(0o644),
            ..Entry::new("main.ts", Kind::File)
        };
        assert_eq!(entry.kind_label(), "TypeScript");
        assert_eq!(entry.permission_text().as_deref(), Some("rw-r--r--"));
        entry.name = ".env".into();
        assert_eq!(entry.extension(), "");
        entry.name = "data.xyz".into();
        assert_eq!(entry.kind_label(), "XYZ file");
    }
}
