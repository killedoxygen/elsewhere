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
}
