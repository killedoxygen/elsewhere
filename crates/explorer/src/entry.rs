//! One thing in a folder, as much as a listing says about it.
use std::time::SystemTime;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Folder,
    File,
    Link,
    Other,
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
}

impl Entry {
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
            name: "main.ts".into(),
            kind: Kind::File,
            size: 0,
            modified: None,
            hidden: false,
            target: None,
            permissions: Some(0o644),
        };
        assert_eq!(entry.kind_label(), "TypeScript");
        assert_eq!(entry.permission_text().as_deref(), Some("rw-r--r--"));
        entry.name = ".env".into();
        assert_eq!(entry.extension(), "");
        entry.name = "data.xyz".into();
        assert_eq!(entry.kind_label(), "XYZ file");
    }
}
