//! Words for numbers: sizes, dates and counts.
use std::time::SystemTime;

pub fn bytes(n: u64) -> String {
    if n < 1024 {
        return format!("{n} B");
    }
    let mut amount = n as f64;
    let mut unit = "B";
    for next in ["KB", "MB", "GB", "TB", "PB", "EB"] {
        amount /= 1024.;
        unit = next;
        if amount < 1024. {
            break;
        }
    }
    if amount >= 10. || amount.fract() == 0. {
        format!("{amount:.0} {unit}")
    } else {
        format!("{amount:.1} {unit}")
    }
}

pub fn date(value: Option<SystemTime>) -> String {
    use chrono::{DateTime, Datelike, Local};
    let Some(value) = value else {
        return String::new();
    };
    let when = DateTime::<Local>::from(value);
    let today = Local::now().date_naive();
    let pattern = match (today - when.date_naive()).num_days() {
        0 => "Today %H:%M",
        1 => "Yesterday %H:%M",
        _ if today.year() == when.year() => "%b %-d",
        _ => "%b %-d, %Y",
    };
    when.format(pattern).to_string()
}

/// "1 item", "14 items".
pub fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_keep_one_decimal_only_below_ten() {
        assert_eq!(bytes(943), "943 B");
        assert_eq!(bytes(1024), "1 KB");
        assert_eq!(bytes(1740), "1.7 KB");
        assert_eq!(bytes(96 * 1024 * 1024), "96 MB");
    }

    #[test]
    fn counts_agree_in_number() {
        assert_eq!(count(1, "item", "items"), "1 item");
        assert_eq!(count(0, "item", "items"), "0 items");
    }
}
