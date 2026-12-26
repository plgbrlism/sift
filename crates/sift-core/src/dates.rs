use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use exif::{In, Reader, Tag, Value};

use crate::media::Kind;

/// Best trusted capture date for a media file: `YYYY-MM-DD` plus its source.
/// mtime is deliberately not used; copy/restore dates are not capture dates.
pub fn extract(path: &Path, kind: Kind) -> (Option<String>, &'static str) {
    match kind {
        Kind::Image => {
            if let Some(date) = exif_date(path) {
                return (Some(date), "exif");
            }
        }
        Kind::Video => {
            if let Some(secs) = crate::video::mp4_creation_secs(path)
                && let Some(date) = unix_date(secs)
            {
                return (Some(date), "video");
            }
        }
    }
    if let Some(date) = filename_date(path) {
        return (Some(date), "filename");
    }
    (None, "")
}

fn exif_date(path: &Path) -> Option<String> {
    let file = File::open(path).ok()?;
    let mut reader = BufReader::new(file);
    let exif = Reader::new().read_from_container(&mut reader).ok()?;
    for tag in [Tag::DateTimeOriginal, Tag::DateTimeDigitized, Tag::DateTime] {
        let Some(field) = exif.get_field(tag, In::PRIMARY) else {
            continue;
        };
        let Value::Ascii(values) = &field.value else {
            continue;
        };
        let Some(raw) = values.first() else {
            continue;
        };
        let Ok(text) = std::str::from_utf8(raw) else {
            continue;
        };
        if raw.len() >= 10 && raw[..10].is_ascii() {
            let date = text[..10].replace(':', "-");
            if let Some((y, m, d)) = parse_ymd(&date) {
                return Some(format!("{y:04}-{m:02}-{d:02}"));
            }
        }
    }
    None
}

pub fn filename_date(path: &Path) -> Option<String> {
    let name = path.file_stem()?.to_string_lossy();
    date_from_name(&name)
}

struct Run<'a> {
    start: usize,
    text: &'a str,
}

fn digit_runs(name: &str) -> Vec<Run<'_>> {
    let mut runs = Vec::new();
    let bytes = name.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            runs.push(Run {
                start,
                text: &name[start..i],
            });
        } else {
            i += 1;
        }
    }
    runs
}

fn gap_is_separator(name: &str, from: usize, to: usize) -> bool {
    let Some(gap) = name.get(from..to) else {
        return false;
    };
    !gap.is_empty()
        && gap.len() <= 2
        && gap
            .chars()
            .all(|c| matches!(c, '-' | '_' | ' ' | '.' | ':'))
}

fn ymd_string(y: i64, m: u32, d: u32) -> Option<String> {
    valid_ymd(y, m, d).then(|| format!("{y:04}-{m:02}-{d:02}"))
}

pub fn date_from_name(name: &str) -> Option<String> {
    let runs = digit_runs(name);
    let mut candidates: Vec<(usize, String)> = Vec::new();

    // Separated calendar dates: YYYY-MM-DD / YYYY_MM_DD / MM-DD-YYYY (when unambiguous).
    for idx in 0..runs.len().saturating_sub(2) {
        let (a, b, c) = (&runs[idx], &runs[idx + 1], &runs[idx + 2]);
        let Some(a_end) = a.start.checked_add(a.text.len()) else {
            continue;
        };
        let Some(b_end) = b.start.checked_add(b.text.len()) else {
            continue;
        };
        if !gap_is_separator(name, a_end, b.start) || !gap_is_separator(name, b_end, c.start) {
            continue;
        }
        if a.text.len() == 4 && b.text.len() <= 2 && c.text.len() <= 2 {
            let (Ok(y), Ok(m), Ok(d)) = (
                a.text.parse::<i64>(),
                b.text.parse::<u32>(),
                c.text.parse::<u32>(),
            ) else {
                continue;
            };
            if let Some(date) = ymd_string(y, m, d) {
                candidates.push((a.start, date));
            }
        } else if c.text.len() == 4 && a.text.len() <= 2 && b.text.len() <= 2 {
            let (Ok(m), Ok(d), Ok(y)) = (
                a.text.parse::<u32>(),
                b.text.parse::<u32>(),
                c.text.parse::<i64>(),
            ) else {
                continue;
            };
            // Accept MM-DD-YYYY only when the day is >12 to avoid guessing DD-MM.
            if d > 12
                && let Some(date) = ymd_string(y, m, d)
            {
                candidates.push((a.start, date));
            }
        }
    }

    for run in &runs {
        let len = run.text.len();
        let start = run.start;
        if len == 8 || len == 12 || len == 14 {
            if let (Ok(y), Ok(m), Ok(d)) = (
                run.text[0..4].parse::<i64>(),
                run.text[4..6].parse::<u32>(),
                run.text[6..8].parse::<u32>(),
            ) && let Some(date) = ymd_string(y, m, d)
            {
                candidates.push((start, date));
            }
        } else if len == 10 {
            if let Ok(secs) = run.text.parse::<u64>()
                && let Some(date) = plausible_name_epoch(secs)
            {
                candidates.push((start, date));
            }
        } else if len == 13
            && let Ok(ms) = run.text.parse::<u64>()
            && let Some(date) = plausible_name_epoch(ms / 1000)
        {
            candidates.push((start, date));
        }
    }

    candidates
        .into_iter()
        .min_by_key(|(pos, _)| *pos)
        .map(|(_, date)| date)
}

fn plausible_name_epoch(secs: u64) -> Option<String> {
    let date = unix_date(secs)?;
    let (y, _, _) = parse_ymd(&date)?;
    (2000..=2035).contains(&y).then_some(date)
}

pub fn parse_ymd(date: &str) -> Option<(i64, u32, u32)> {
    let mut parts = date.split('-');
    let y = parts.next()?.parse::<i64>().ok()?;
    let m = parts.next()?.parse::<u32>().ok()?;
    let d = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() || !valid_ymd(y, m, d) {
        return None;
    }
    Some((y, m, d))
}

pub fn valid_ymd(y: i64, m: u32, d: u32) -> bool {
    if !(1970..=2099).contains(&y) || !(1..=12).contains(&m) || d == 0 {
        return false;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let max = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    d <= max
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

pub fn unix_date(secs: u64) -> Option<String> {
    let secs = i64::try_from(secs).ok()?;
    let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
    (1970..=2099)
        .contains(&y)
        .then(|| format!("{y:04}-{m:02}-{d:02}"))
}

pub const MONTH_NAMES: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

pub fn month_name(month: u32) -> Option<&'static str> {
    MONTH_NAMES.get(month.saturating_sub(1) as usize).copied()
}

pub fn month_label(year: i64, month: u32) -> Option<String> {
    let name = month_name(month)?;
    Some(format!("{year:04}-{month:02}-{name}"))
}

pub fn month_label_for_date(date: &str) -> Option<String> {
    let (year, month, _) = parse_ymd(date)?;
    month_label(year, month)
}

/// ISO week parts: ISO week-year, week number, and month of the week's Thursday.
pub fn iso_week_parts(date: &str) -> Option<(i64, u32, u32)> {
    let (y, m, d) = parse_ymd(date)?;
    let days = days_from_civil(y, m, d);
    let weekday = (days + 3).rem_euclid(7); // Monday = 0
    let thursday = days + (3 - weekday);
    let (iso_year, thursday_month, _) = civil_from_days(thursday);
    let jan1 = days_from_civil(iso_year, 1, 1);
    let week = (thursday - jan1) / 7 + 1;
    Some((iso_year, week as u32, thursday_month))
}

/// ISO-8601 week key (Monday start), e.g. `2025-W01`.
pub fn iso_week(date: &str) -> Option<String> {
    let (iso_year, week, _) = iso_week_parts(date)?;
    Some(format!("{iso_year:04}-W{week:02}"))
}

/// Month-local week: `(year, month, week)` with days 1-7 = week 1, 8-14 = week 2, etc.
pub fn week_of_month_parts(date: &str) -> Option<(i64, u32, u32)> {
    let (year, month, day) = parse_ymd(date)?;
    Some((year, month, (day - 1) / 7 + 1))
}

/// Stable month-local week key, e.g. `2026-01-W05`.
pub fn week_of_month_key(date: &str) -> Option<String> {
    let (year, month, week) = week_of_month_parts(date)?;
    Some(format!("{year:04}-{month:02}-W{week:02}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filename_patterns() {
        assert_eq!(
            date_from_name("IMG_20240101_011233_338").as_deref(),
            Some("2024-01-01")
        );
        assert_eq!(
            date_from_name("IMG20221117143431").as_deref(),
            Some("2022-11-17")
        );
        assert_eq!(
            date_from_name("Screenshot_2023-03-06-07-17-36-40_x").as_deref(),
            Some("2023-03-06")
        );
        assert_eq!(
            date_from_name("2025-09-01-204908756").as_deref(),
            Some("2025-09-01")
        );
        assert_eq!(
            date_from_name("CamScanner 11-17-2025 00.40").as_deref(),
            Some("2025-11-17")
        );
        assert_eq!(
            date_from_name("FB_IMG_1638853300385").as_deref(),
            Some("2021-12-07")
        );
        assert_eq!(
            date_from_name("1677316598401").as_deref(),
            Some("2023-02-25")
        );
        assert_eq!(
            date_from_name("Snapchat-1649238538").as_deref(),
            Some("2022-04-06")
        );
        assert_eq!(date_from_name("received_334856870498531"), None);
        assert_eq!(date_from_name("DSC_0092"), None);
        assert_eq!(date_from_name("PicsArt_07-29-08.57.21"), None);
        assert_eq!(date_from_name("system_requirements"), None);
        assert_eq!(date_from_name("not_2023-99-99"), None);
    }

    #[test]
    fn iso_week_boundaries() {
        assert_eq!(iso_week("2021-01-01").as_deref(), Some("2020-W53"));
        assert_eq!(iso_week("2024-12-30").as_deref(), Some("2025-W01"));
        assert_eq!(iso_week("2023-01-01").as_deref(), Some("2022-W52"));
        assert_eq!(iso_week("2025-04-07").as_deref(), Some("2025-W15"));
    }

    #[test]
    fn month_labels_are_stable() {
        let expected = [
            "2026-01-january",
            "2026-02-february",
            "2026-03-march",
            "2026-04-april",
            "2026-05-may",
            "2026-06-june",
            "2026-07-july",
            "2026-08-august",
            "2026-09-september",
            "2026-10-october",
            "2026-11-november",
            "2026-12-december",
        ];
        for (index, label) in expected.iter().enumerate() {
            let month = index as u32 + 1;
            let date = format!("2026-{month:02}-15");
            assert_eq!(month_label_for_date(&date).as_deref(), Some(*label));
        }
        assert_eq!(month_label(2026, 13), None);
    }

    #[test]
    fn week_of_month_resets_each_month() {
        assert_eq!(week_of_month_parts("2026-01-01"), Some((2026, 1, 1)));
        assert_eq!(week_of_month_parts("2026-01-07"), Some((2026, 1, 1)));
        assert_eq!(week_of_month_parts("2026-01-08"), Some((2026, 1, 2)));
        assert_eq!(week_of_month_parts("2026-01-28"), Some((2026, 1, 4)));
        assert_eq!(week_of_month_parts("2026-01-29"), Some((2026, 1, 5)));
        assert_eq!(week_of_month_parts("2026-02-01"), Some((2026, 2, 1)));
        assert_eq!(
            week_of_month_key("2026-01-31").as_deref(),
            Some("2026-01-W05")
        );
        assert_eq!(
            week_of_month_key("2026-02-01").as_deref(),
            Some("2026-02-W01")
        );
    }

    #[test]
    fn iso_week_parts_use_thursday_month() {
        assert_eq!(iso_week_parts("2025-12-29"), Some((2026, 1, 1)));
        assert_eq!(iso_week_parts("2026-01-04"), Some((2026, 1, 1)));
        assert_eq!(iso_week_parts("2021-01-01"), Some((2020, 53, 12)));
        assert_eq!(iso_week_parts("2024-12-30"), Some((2025, 1, 1)));
        assert_eq!(iso_week_parts("2025-04-07"), Some((2025, 15, 4)));
    }

    #[test]
    fn unix_dates() {
        assert_eq!(unix_date(0).as_deref(), Some("1970-01-01"));
        assert_eq!(unix_date(1_700_000_000).as_deref(), Some("2023-11-14"));
    }
}
