//! Offline history plus plain text from the same feed the updater already reads.
use super::{RELEASES, Updates};
use chrono::{DateTime, NaiveDate};
use semver::Version;
use std::sync::LazyLock;

pub(super) static INSTALLED: LazyLock<Version> =
    LazyLock::new(|| Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo version"));

pub struct Entry {
    pub version: Version,
    pub date: Option<NaiveDate>,
    pub title: String,
    pub summary: String,
}

impl Entry {
    pub fn url(&self) -> String {
        format!("{RELEASES}/tag/v{}", self.version)
    }

    pub fn installed(&self) -> bool {
        self.version.cmp_precedence(&INSTALLED).is_eq()
    }

    fn matches(&self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        let text = format!("v{} {} {}", self.version, self.title, self.summary).to_lowercase();
        query.split_whitespace().all(|word| text.contains(word))
    }

    // GitHub also supplies installation boilerplate, links and generated diffs.
    // Only show a short introductory paragraph. The link always comes from the tag.
    pub(super) fn published(version: Version, date: Option<&str>, body: &str) -> Self {
        Self {
            title: format!("Elsewhere {version}"),
            version,
            date: date
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|d| d.date_naive()),
            summary: introduction(body)
                .unwrap_or_else(|| "See the full release notes on GitHub.".to_owned()),
        }
    }

    fn bundled(section: &str) -> Option<Self> {
        let mut lines = section
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty());
        let (version, date) = lines.next()?.strip_suffix(')')?.split_once(" (")?;
        Some(Self {
            version: version.parse().ok()?,
            date: Some(date.parse().ok()?),
            title: lines.next()?.strip_prefix("### ")?.to_owned(),
            summary: lines.collect::<Vec<_>>().join(" "),
        })
    }
}

fn introduction(body: &str) -> Option<String> {
    let mut text = String::new();
    for line in body.trim().lines().map(str::trim) {
        if line.is_empty() {
            break;
        }
        if text.len() + line.len() > 900
            || line.starts_with(['#', '*', '-', '>'])
            || line.contains(['<', '>', '[', ']', '`'])
            || line.contains("://")
            || line.chars().any(char::is_control)
        {
            return None;
        }
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(line);
    }
    (!text.is_empty()).then(|| text.replace("**", ""))
}

impl Updates {
    /// Filtering, keyboard selection and the visible rows share the same order.
    pub fn changes(&self, query: &str) -> impl Iterator<Item = &Entry> {
        let query = query.trim().to_lowercase();
        self.changelog
            .iter()
            .filter(move |entry| entry.matches(&query))
    }
}

const HISTORY: &str = include_str!("../../../CHANGELOG.md");

/// Prefer the reviewed entry when both sources cover the same release. A new
/// build without its own write-up must still identify the installed version.
pub(super) fn history(current: &Version, feed: Vec<Entry>) -> Vec<Entry> {
    let mut entries: Vec<_> = HISTORY
        .split("\n## ")
        .skip(1)
        .filter_map(Entry::bundled)
        .filter(|note| !note.version.cmp_precedence(current).is_gt())
        .chain(feed)
        .collect();
    if !entries
        .iter()
        .any(|e| e.version.cmp_precedence(current).is_eq())
    {
        entries.push(Entry::published(current.clone(), None, ""));
    }
    entries.sort_by(|a, b| b.version.cmp_precedence(&a.version));
    entries.dedup_by(|a, b| a.version.cmp_precedence(&b.version).is_eq());
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_releases_have_dates_and_readable_notes() {
        let mut last: Option<Version> = None;
        for section in HISTORY.split("\n## ").skip(1) {
            let item = Entry::bundled(section).expect("version, date and title");
            assert!(last.is_none_or(|v| v.cmp_precedence(&item.version).is_gt()));
            assert!(!item.title.is_empty() && !item.summary.is_empty());
            last = Some(item.version);
        }
        assert!(last.is_some());
    }

    #[test]
    fn reviewed_notes_win_and_unlisted_builds_still_have_a_current_entry() {
        let current = Version::parse("0.0.1-dev.9").unwrap();
        let entry = |v: &str| Entry::published(v.parse().unwrap(), None, "From GitHub");
        let log = history(&current, vec![entry("0.0.1-dev.7"), entry("0.0.1-dev.10")]);
        assert_eq!(log[0].version.to_string(), "0.0.1-dev.10");
        assert_eq!(log[1].version, current);
        let matching: Vec<_> = log.iter().filter(|e| e.matches("dev.7")).collect();
        assert_eq!(matching.len(), 1);
        assert!(matching[0].matches("address panes"));
    }

    #[test]
    fn only_a_short_plain_intro_precedes_the_release_link() {
        let entry =
            |body| Entry::published(Version::new(1, 2, 3), Some("2026-12-15T00:15:00Z"), body);
        let intro = entry("Open **Settings**\r\nto see updates.\r\n\r\n## Downloads");
        assert_eq!(intro.summary, "Open Settings to see updates.");
        assert_eq!(intro.date.unwrap().to_string(), "2026-12-15");
        assert!(introduction(&"x".repeat(901)).is_none());
        for text in [
            "**Mac with Apple silicon**",
            "Go [here](file:///)",
            "<b>Get it</b>",
        ] {
            let note = entry(text);
            assert_eq!(note.summary, entry("").summary);
            assert_eq!(note.url(), format!("{RELEASES}/tag/v1.2.3"));
        }
    }
}
