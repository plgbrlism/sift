use anyhow::{Result, bail};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use serde_json::Value;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use exif::{In, Reader, Tag, Value as ExifValue};

use crate::error::{ErrorCode, coded};
use crate::media::Kind;

pub const CATALOG_INDEX_VERSION: &str = "4";
const DATE_POLICY_VERSION: &str = "1";
const MAX_SIDECAR_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    pub date: Option<String>,
    pub datetime: Option<String>,
    pub source: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DatePolicy {
    zone_name: String,
    zone: TimeZone,
    today: String,
    tomorrow: String,
    metadata_min: String,
    filename_min: String,
}

fn valid_ymd(y: i64, m: u32, d: u32) -> bool {
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || d == 0 {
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

fn date_string(y: i64, m: u32, d: u32) -> Option<String> {
    valid_ymd(y, m, d).then(|| format!("{y:04}-{m:02}-{d:02}"))
}

fn valid_hms(h: u32, m: u32, s: u32) -> Option<String> {
    (h < 24 && m < 60 && s < 60).then(|| format!("{h:02}:{m:02}:{s:02}"))
}

fn mtime_ns(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

fn sibling_path(path: &Path, suffix: &str) -> Option<PathBuf> {
    let name = path.file_name()?;
    let mut name = name.to_os_string();
    name.push(suffix);
    Some(path.with_file_name(name))
}

fn sidecar_paths(path: &Path) -> [Option<PathBuf>; 2] {
    [
        sibling_path(path, ".supplemental-metadata.json"),
        sibling_path(path, ".json"),
    ]
}

fn first_sidecar(path: &Path) -> Option<(PathBuf, &'static str, std::fs::Metadata)> {
    sidecar_paths(path)
        .into_iter()
        .flatten()
        .find_map(|sidecar| {
            let kind = if sidecar
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".supplemental-metadata.json"))
            {
                "supplemental"
            } else {
                "json"
            };
            std::fs::metadata(&sidecar)
                .ok()
                .filter(|meta| meta.is_file())
                .map(|meta| (sidecar, kind, meta))
        })
}

fn sidecar_fingerprint(path: &Path) -> String {
    let Some((_, kind, meta)) = first_sidecar(path) else {
        return "missing".to_string();
    };
    format!("{kind}:{}:{}", meta.len(), mtime_ns(&meta))
}

fn parse_sidecar_timestamp(value: &Value) -> Option<u64> {
    let secs = match value {
        Value::Number(number) => number.as_u64()?,
        Value::String(text) => {
            if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            text.parse::<u64>().ok()?
        }
        _ => return None,
    };
    (secs > 0).then_some(secs)
}

impl DatePolicy {
    pub fn new(zone_name: &str, today: Option<&str>) -> Result<Self> {
        let zone = TimeZone::get(zone_name).map_err(|_| {
            coded(
                ErrorCode::InvalidInput,
                format!("invalid IANA time zone: {zone_name}"),
            )
        })?;
        let today = match today {
            Some(d) => {
                let Some((y, m, day)) = crate::dates::parse_ymd(d) else {
                    bail!(coded(ErrorCode::InvalidInput, format!("invalid date: {d}")));
                };
                date_string(y, m, day).unwrap()
            }
            None => ZonedDateTime::now()
                .with_time_zone(zone.clone())
                .date()
                .to_string(),
        };
        let (y, m, d) = parse_date(&today)
            .ok_or_else(|| coded(ErrorCode::InvalidInput, format!("invalid date: {today}")))?;
        // Date arithmetic on a Gregorian calendar.
        let tomorrow = next_date(y, m, d);
        Ok(Self {
            zone_name: zone_name.to_string(),
            zone,
            today,
            tomorrow,
            metadata_min: "1970-01-01".to_string(),
            filename_min: "2000-01-01".to_string(),
        })
    }

    pub fn zone_name(&self) -> &str {
        &self.zone_name
    }

    fn scope_key(&self) -> String {
        format!("{DATE_POLICY_VERSION}|{}", self.zone_name)
    }

    pub fn cache_key(&self, path: &Path) -> String {
        format!("{}|{}", self.scope_key(), sidecar_fingerprint(path))
    }

    pub fn capture_cache_key(&self, path: &Path, source: Option<&str>) -> String {
        if matches!(source, None | Some("sidecar" | "filename")) {
            self.cache_key(path)
        } else {
            self.scope_key()
        }
    }

    pub fn local_datetime(&self, unix_secs: i64) -> Option<(String, String)> {
        let ts = Timestamp::from_second(unix_secs).ok()?;
        let local = ts.to_zoned_datetime(self.zone.clone());
        let date = local.date().to_string();
        if date.as_str() < self.metadata_min.as_str() || date.as_str() > self.today.as_str() {
            return None;
        }
        let dt = local.datetime().to_string();
        let dt = dt.get(..19).unwrap_or(&dt).to_string();
        Some((date, dt))
    }

    pub fn date_in_file_range(&self, date: &str) -> bool {
        date >= self.metadata_min.as_str() && date <= self.today.as_str()
    }

    pub fn resolve(&self, path: &Path, kind: Kind) -> Capture {
        match kind {
            Kind::Image => {
                let exif = File::open(path).ok().and_then(|file| {
                    let mut reader = BufReader::new(file);
                    Reader::new().read_from_container(&mut reader).ok()
                });
                if let Some(capture) = exif.as_ref().and_then(|e| self.capture_from_exif(e)) {
                    return capture;
                }
            }
            Kind::Video => {
                if let Some(secs) = crate::probe::mp4_creation_secs(path)
                    && let Some(capture) = self.capture_from_video_secs(secs)
                {
                    return capture;
                }
            }
        }
        self.finish_capture(path)
    }

    pub fn resolve_from_parts(
        &self,
        path: &Path,
        kind: Kind,
        exif: Option<&exif::Exif>,
        mp4_secs: Option<u64>,
    ) -> Capture {
        match kind {
            Kind::Image => {
                if let Some(capture) = exif.and_then(|e| self.capture_from_exif(e)) {
                    return capture;
                }
            }
            Kind::Video => {
                if let Some(secs) = mp4_secs
                    && let Some(capture) = self.capture_from_video_secs(secs)
                {
                    return capture;
                }
            }
        }
        self.finish_capture(path)
    }

    fn finish_capture(&self, path: &Path) -> Capture {
        if let Some(capture) = self.sidecar_capture(path) {
            return capture;
        }
        if let Some(capture) = self.filename_capture(path) {
            return capture;
        }
        Capture {
            date: None,
            datetime: None,
            source: None,
        }
    }

    fn sidecar_capture(&self, path: &Path) -> Option<Capture> {
        let (sidecar, _, meta) = first_sidecar(path)?;
        if meta.len() > MAX_SIDECAR_BYTES {
            return None;
        }
        let bytes = std::fs::read(&sidecar).ok()?;
        let root = serde_json::from_slice::<Value>(&bytes).ok()?;
        for key in ["photoTakenTime", "creationTime"] {
            let secs = root
                .get(key)
                .and_then(|time| time.get("timestamp"))
                .and_then(parse_sidecar_timestamp);
            if let Some(secs) = secs
                && let Some(capture) =
                    self.capture_from_epoch_secs(secs, "sidecar", self.today.as_str())
            {
                return Some(capture);
            }
        }
        None
    }

    fn capture_from_epoch_secs(&self, secs: u64, source: &str, max_date: &str) -> Option<Capture> {
        let secs = i64::try_from(secs).ok()?;
        let ts = Timestamp::from_second(secs).ok()?;
        let local = ts.to_zoned_datetime(self.zone.clone());
        let date = local.date().to_string();
        if date.as_str() < self.metadata_min.as_str() || date.as_str() > max_date {
            return None;
        }
        let dt = local.datetime().to_string();
        let dt = dt.get(..19).unwrap_or(&dt).to_string();
        Some(Capture {
            date: Some(date),
            datetime: Some(dt),
            source: Some(source.into()),
        })
    }

    pub fn capture_from_video_secs(&self, secs: u64) -> Option<Capture> {
        self.capture_from_epoch_secs(secs, "video", self.tomorrow.as_str())
    }

    pub fn capture_from_exif(&self, exif: &exif::Exif) -> Option<Capture> {
        for tag in [Tag::DateTimeOriginal, Tag::DateTimeDigitized, Tag::DateTime] {
            let Some(field) = exif.get_field(tag, In::PRIMARY) else {
                continue;
            };
            let ExifValue::Ascii(values) = &field.value else {
                continue;
            };
            let Some(raw) = values.first() else {
                continue;
            };
            let Ok(text) = std::str::from_utf8(raw) else {
                continue;
            };
            let text = text.trim_matches(char::from(0)).trim();
            if let Some((date, dt)) = parse_exif_datetime(text)
                && date >= self.metadata_min
                && date <= self.tomorrow
            {
                return Some(Capture {
                    date: Some(date),
                    datetime: Some(dt),
                    source: Some("exif".into()),
                });
            }
        }
        None
    }

    fn filename_capture(&self, path: &Path) -> Option<Capture> {
        let name = path.file_stem()?.to_string_lossy();
        let runs = digit_runs(&name);
        let mut candidates: Vec<(String, Option<String>)> = Vec::new();

        for idx in 0..runs.len().saturating_sub(2) {
            let (a, b, c) = (&runs[idx], &runs[idx + 1], &runs[idx + 2]);
            let Some(a_end) = a.start.checked_add(a.text.len()) else {
                continue;
            };
            let Some(b_end) = b.start.checked_add(b.text.len()) else {
                continue;
            };
            if !gap_is_separator(&name, a_end, b.start) || !gap_is_separator(&name, b_end, c.start)
            {
                continue;
            }
            let date = if a.text.len() == 4 && b.text.len() <= 2 && c.text.len() <= 2 {
                let (Ok(y), Ok(m), Ok(d)) = (
                    a.text.parse::<i64>(),
                    b.text.parse::<u32>(),
                    c.text.parse::<u32>(),
                ) else {
                    continue;
                };
                date_string(y, m, d)
            } else if c.text.len() == 4 && a.text.len() <= 2 && b.text.len() <= 2 {
                let (Ok(x), Ok(y), Ok(year)) = (
                    a.text.parse::<u32>(),
                    b.text.parse::<u32>(),
                    c.text.parse::<i64>(),
                ) else {
                    continue;
                };
                let (month, day) = if x >= 13 && y <= 12 {
                    (y, x)
                } else if y >= 13 && x <= 12 {
                    (x, y)
                } else {
                    continue;
                };
                date_string(year, month, day)
            } else {
                None
            };
            if let Some(date) = date {
                candidates.push((date, following_time(&name, &runs, idx + 2)));
            }
        }

        for (idx, run) in runs.iter().enumerate() {
            let len = run.text.len();
            if len == 8 {
                let time = following_time(&name, &runs, idx);
                if (time.is_some() || camera_date_prefix(&name, run.start))
                    && let Some(date) = compact_date(run.text)
                {
                    candidates.push((date, time));
                }
            } else if len == 12 || len == 14 {
                let Some(date) = compact_date(run.text) else {
                    continue;
                };
                let time = if len == 12 {
                    valid_hms(
                        run.text[8..10].parse().ok()?,
                        run.text[10..12].parse().ok()?,
                        0,
                    )
                } else {
                    valid_hms(
                        run.text[8..10].parse().ok()?,
                        run.text[10..12].parse().ok()?,
                        run.text[12..14].parse().ok()?,
                    )
                };
                candidates.push((date, time));
            }
        }

        let date = candidates.first()?.0.clone();
        if candidates.iter().any(|(other, _)| *other != date) {
            return None;
        }
        let mut time = None;
        for (_, candidate_time) in candidates {
            let Some(candidate_time) = candidate_time else {
                continue;
            };
            if time.as_ref().is_some_and(|time| *time != candidate_time) {
                return None;
            }
            time = Some(candidate_time);
        }
        self.filename_capture_from(date, time)
    }

    fn filename_capture_from(&self, date: String, time: Option<String>) -> Option<Capture> {
        if date < self.filename_min || date > self.today {
            return None;
        }
        let datetime = time.map(|t| format!("{date}T{t}"));
        Some(Capture {
            date: Some(date),
            datetime,
            source: Some("filename".into()),
        })
    }
}

fn compact_date(text: &str) -> Option<String> {
    let y = text.get(0..4)?.parse::<i64>().ok()?;
    let m = text.get(4..6)?.parse::<u32>().ok()?;
    let d = text.get(6..8)?.parse::<u32>().ok()?;
    date_string(y, m, d)
}

fn camera_date_prefix(name: &str, start: usize) -> bool {
    let Some(prefix) = name.get(..start) else {
        return false;
    };
    let prefix = prefix.trim_end_matches(|c| matches!(c, '_' | '-' | ' '));
    ["img", "vid", "pxl", "mvimg", "screenshot"]
        .iter()
        .any(|known| prefix.eq_ignore_ascii_case(known))
}

fn parse_exif_datetime(text: &str) -> Option<(String, String)> {
    let bytes = text.as_bytes();
    if bytes.len() < 19 {
        return None;
    }
    let sep = bytes[10] as char;
    if !matches!(sep, ' ' | 'T') {
        return None;
    }
    let date_part = text.get(0..10)?.replace(':', "-");
    let time_part = text.get(11..19)?;
    let (y, m, d) = parse_date(&date_part)?;
    let th = time_part.get(0..2)?.parse::<u32>().ok()?;
    let tm = time_part.get(3..5)?.parse::<u32>().ok()?;
    let ts = time_part.get(6..8)?.parse::<u32>().ok()?;
    let time = valid_hms(th, tm, ts)?;
    let date = format!("{y:04}-{m:02}-{d:02}");
    Some((date.clone(), format!("{date}T{time}")))
}

fn parse_date(date: &str) -> Option<(i64, u32, u32)> {
    let mut parts = date.split('-');
    let y = parts.next()?.parse::<i64>().ok()?;
    let m = parts.next()?.parse::<u32>().ok()?;
    let d = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() || !valid_ymd(y, m, d) {
        return None;
    }
    Some((y, m, d))
}

fn next_date(y: i64, m: u32, d: u32) -> String {
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let max = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 31,
    };
    if d < max {
        format!("{y:04}-{m:02}-{:02}", d + 1)
    } else if m < 12 {
        format!("{y:04}-{:02}-01", m + 1)
    } else {
        format!("{:04}-01-01", y + 1)
    }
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

fn following_time(name: &str, runs: &[Run<'_>], date_last: usize) -> Option<String> {
    let run = runs.get(date_last + 1)?;
    if run.text.len() != 6 {
        return None;
    }
    let prev = runs.get(date_last)?;
    let prev_end = prev.start + prev.text.len();
    if !gap_is_separator(name, prev_end, run.start) {
        return None;
    }
    valid_hms(
        run.text[0..2].parse().ok()?,
        run.text[2..4].parse().ok()?,
        run.text[4..6].parse().ok()?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sift-date-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn filename_ranges_and_ambiguity() {
        let p = DatePolicy::new("UTC", Some("2026-12-31")).unwrap();
        let path = |name: &str| PathBuf::from(format!("/tmp/{name}.jpg"));
        assert_eq!(
            p.filename_capture(&path("IMG_20240101_011233_338"))
                .unwrap()
                .date
                .as_deref(),
            Some("2024-01-01")
        );
        assert_eq!(
            p.filename_capture(&path("IMG_20201127_231237_179"))
                .unwrap()
                .datetime
                .as_deref(),
            Some("2020-11-27T23:12:37")
        );
        assert_eq!(
            p.filename_capture(&path("IMG20221117143430"))
                .unwrap()
                .datetime
                .as_deref(),
            Some("2022-11-17T14:34:30")
        );
        assert!(p.filename_capture(&path("31-12-2024")).is_some());
        assert!(p.filename_capture(&path("not_2023-99-99")).is_none());
        assert!(p.filename_capture(&path("13-12-2024")).is_some());
        assert!(p.filename_capture(&path("12-12-2024")).is_none());
        assert!(p.filename_capture(&path("1999-12-31")).is_none());
        assert!(p.filename_capture(&path("20261231_120000")).is_some());
        assert!(p.filename_capture(&path("20270101_120000")).is_none());
        assert!(p.filename_capture(&path("20241231")).is_none());
        assert!(p.filename_capture(&path("IMG_20240101")).is_some());
        assert!(p.filename_capture(&path("Screenshot_20240101")).is_some());
        assert!(p.filename_capture(&path("Snapchat-1326110407")).is_none());
        assert!(p.filename_capture(&path("FB_IMG_1638853300385")).is_none());
        assert!(p.filename_capture(&path("1677316598401")).is_none());
        assert!(p.filename_capture(&path("2024-01-01_2024-02-02")).is_none());
    }

    #[test]
    fn video_instant_uses_library_time_zone() {
        let utc = DatePolicy::new("UTC", Some("2026-12-31")).unwrap();
        let india = DatePolicy::new("Asia/Kolkata", Some("2026-12-31")).unwrap();
        let ts = Timestamp::from_second(1_798_760_700).unwrap(); // 2026-12-31T23:45:00Z
        assert_eq!(
            ts.to_zoned_datetime(utc.zone.clone()).date().to_string(),
            "2026-12-31"
        );
        assert_eq!(
            ts.to_zoned_datetime(india.zone.clone()).date().to_string(),
            "2027-01-01"
        );
        let _ = india.tomorrow;
    }

    #[test]
    fn sidecar_timestamps_validate_types_and_range() {
        assert_eq!(
            parse_sidecar_timestamp(&json!(1_700_000_000)),
            Some(1_700_000_000)
        );
        assert_eq!(
            parse_sidecar_timestamp(&json!("1700000000")),
            Some(1_700_000_000)
        );
        assert_eq!(parse_sidecar_timestamp(&json!(1_700_000_000.0)), None);
        assert_eq!(parse_sidecar_timestamp(&json!(-1)), None);
        assert_eq!(parse_sidecar_timestamp(&json!(0)), None);
        assert_eq!(parse_sidecar_timestamp(&json!("+1")), None);
        assert_eq!(parse_sidecar_timestamp(&json!("1.0")), None);
        assert_eq!(parse_sidecar_timestamp(&json!("")), None);
        assert_eq!(parse_sidecar_timestamp(&json!(null)), None);
    }

    #[test]
    fn sidecar_lookup_precedence_and_cache_key() {
        let dir = temp_dir("sidecar");
        let media = dir.join("Snapchat-1326110407.jpg");
        fs::write(&media, b"x").unwrap();
        let supplemental = sibling_path(&media, ".supplemental-metadata.json").unwrap();
        let fallback = sibling_path(&media, ".json").unwrap();
        let policy = DatePolicy::new("Asia/Manila", Some("2026-12-31")).unwrap();
        let utc = DatePolicy::new("UTC", Some("2026-12-31")).unwrap();

        assert!(policy.resolve(&media, Kind::Image).date.is_none());
        let key_before = policy.cache_key(&media);
        fs::write(
            &supplemental,
            br#"{"photoTakenTime":{"timestamp":"1700000000"},"creationTime":{"timestamp":"1600000000"}}"#,
        )
        .unwrap();
        let capture = policy.resolve(&media, Kind::Image);
        assert_eq!(capture.date.as_deref(), Some("2023-11-15"));
        assert_eq!(capture.source.as_deref(), Some("sidecar"));
        assert_eq!(
            utc.resolve(&media, Kind::Image).date.as_deref(),
            Some("2023-11-14")
        );
        let key_after_add = policy.cache_key(&media);
        assert_ne!(key_before, key_after_add);
        assert_ne!(policy.cache_key(&media), utc.cache_key(&media));

        fs::write(
            &supplemental,
            br#"{"photoTakenTime":{"timestamp":"1704067200"},"creationTime":{"timestamp":"1600000000"}}"#,
        )
        .unwrap();
        let key_after_edit = policy.cache_key(&media);
        assert_ne!(key_after_add, key_after_edit);
        assert_eq!(
            policy.resolve(&media, Kind::Image).date.as_deref(),
            Some("2024-01-01")
        );

        fs::remove_file(&supplemental).unwrap();
        assert_ne!(key_after_edit, policy.cache_key(&media));
        assert!(policy.resolve(&media, Kind::Image).date.is_none());

        fs::write(
            &fallback,
            br#"{"photoTakenTime":{"timestamp":"1704067200"}}"#,
        )
        .unwrap();
        assert_eq!(
            policy.resolve(&media, Kind::Image).date.as_deref(),
            Some("2024-01-01")
        );

        let other = dir.join("other.jpg");
        fs::write(&other, b"x").unwrap();
        assert!(policy.resolve(&other, Kind::Image).date.is_none());

        fs::write(
            &supplemental,
            br#"{"photoTakenTime":{"timestamp":1704067200.0},"creationTime":{"timestamp":"1600000000"}}"#,
        )
        .unwrap();
        assert_eq!(
            policy.resolve(&media, Kind::Image).date.as_deref(),
            Some("2020-09-13")
        );

        fs::write(
            &supplemental,
            br#"{"photoTakenTime":{"timestamp":"1800000000"}}"#,
        )
        .unwrap();
        assert!(policy.resolve(&media, Kind::Image).date.is_none());
        fs::remove_file(&supplemental).unwrap();
        assert_eq!(
            policy.resolve(&media, Kind::Image).date.as_deref(),
            Some("2024-01-01")
        );

        fs::remove_dir_all(dir).ok();
    }
}
