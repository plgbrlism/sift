use anyhow::{Result, bail};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use std::fs::File;
use std::io::BufReader;

use exif::{In, Reader, Tag, Value};

use crate::error::{ErrorCode, coded};
use crate::media::Kind;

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

    pub fn resolve(&self, path: &std::path::Path, kind: Kind) -> Capture {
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
        path: &std::path::Path,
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

    fn finish_capture(&self, path: &std::path::Path) -> Capture {
        if let Some(capture) = self.filename_capture(path) {
            return capture;
        }
        Capture {
            date: None,
            datetime: None,
            source: None,
        }
    }

    pub fn capture_from_video_secs(&self, secs: u64) -> Option<Capture> {
        let ts = Timestamp::from_second(i64::try_from(secs).unwrap_or(i64::MAX)).ok()?;
        let local = ts.to_zoned_datetime(self.zone.clone());
        let date = local.date().to_string();
        if date < self.metadata_min || date > self.tomorrow {
            return None;
        }
        let dt = local.datetime().to_string();
        let dt = dt.get(..19).unwrap_or(&dt).to_string();
        Some(Capture {
            date: Some(date),
            datetime: Some(dt),
            source: Some("video".into()),
        })
    }

    pub fn capture_from_exif(&self, exif: &exif::Exif) -> Option<Capture> {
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

    fn filename_capture(&self, path: &std::path::Path) -> Option<Capture> {
        let name = path.file_stem()?.to_string_lossy();
        let mut candidates: Vec<(usize, usize, Capture)> = Vec::new();
        let runs = digit_runs(&name);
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
            let mut accepted = None;
            if a.text.len() == 4 && b.text.len() <= 2 && c.text.len() <= 2 {
                let (Ok(y), Ok(m), Ok(d)) = (
                    a.text.parse::<i64>(),
                    b.text.parse::<u32>(),
                    c.text.parse::<u32>(),
                ) else {
                    continue;
                };
                accepted = date_string(y, m, d);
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
                accepted = date_string(year, month, day);
            }
            if let Some(date) = accepted {
                let time = following_time(&name, &runs, idx + 2);
                if let Some(capture) = self.filename_capture_from(date, time) {
                    candidates.push((a.start, 0, capture));
                }
            }
        }
        for (idx, run) in runs.iter().enumerate() {
            let len = run.text.len();
            if len == 8 || len == 12 || len == 14 {
                let (Ok(y), Ok(m), Ok(d)) = (
                    run.text[0..4].parse::<i64>(),
                    run.text[4..6].parse::<u32>(),
                    run.text[6..8].parse::<u32>(),
                ) else {
                    continue;
                };
                let Some(date) = date_string(y, m, d) else {
                    continue;
                };
                let time = match len {
                    12 => valid_hms(
                        run.text[8..10].parse().ok()?,
                        run.text[10..12].parse().ok()?,
                        0,
                    ),
                    14 => valid_hms(
                        run.text[8..10].parse().ok()?,
                        run.text[10..12].parse().ok()?,
                        run.text[12..14].parse().ok()?,
                    ),
                    _ => None,
                };
                if let Some(capture) = self.filename_capture_from(date, time) {
                    candidates.push((run.start, 1, capture));
                }
            } else if len == 10 || len == 13 {
                let secs = if len == 10 {
                    run.text.parse::<u64>().ok()
                } else {
                    run.text.parse::<u64>().ok().map(|ms| ms / 1000)
                };
                if let Some(secs) = secs
                    && let Ok(ts) = Timestamp::from_second(secs as i64)
                {
                    let local = ts.to_zoned_datetime(self.zone.clone());
                    let date = local.date().to_string();
                    if let Some(capture) = self.filename_capture_from(date, None) {
                        candidates.push((run.start, 2, capture));
                    }
                }
            }
            let _ = idx;
        }
        candidates.sort_by_key(|(start, order, _)| (*start, *order));
        candidates.into_iter().next().map(|(_, _, capture)| capture)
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
    let prev = &runs[date_last];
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

    #[test]
    fn filename_ranges_and_ambiguity() {
        let p = DatePolicy::new("UTC", Some("2026-12-31")).unwrap();
        let path = |name: &str| std::path::PathBuf::from(format!("/tmp/{name}.jpg"));
        assert_eq!(
            p.filename_capture(&path("IMG_20240101_011233_338"))
                .unwrap()
                .date
                .as_deref(),
            Some("2024-01-01")
        );
        assert_eq!(
            p.filename_capture(&path("IMG20221117143431"))
                .unwrap()
                .datetime
                .as_deref(),
            Some("2022-11-17T14:34:31")
        );
        assert!(p.filename_capture(&path("31-12-2024")).is_some());
        assert!(p.filename_capture(&path("not_2023-99-99")).is_none());
        assert!(p.filename_capture(&path("13-12-2024")).is_some());
        assert!(p.filename_capture(&path("12-12-2024")).is_none());
        assert!(p.filename_capture(&path("1999-12-31")).is_none());
        assert!(p.filename_capture(&path("20261231_120000")).is_some());
        assert!(p.filename_capture(&path("20270101_120000")).is_none());
        let utc = DatePolicy::new("UTC", Some("2026-12-31")).unwrap();
        let india = DatePolicy::new("Asia/Kolkata", Some("2026-12-31")).unwrap();
        assert!(utc.filename_capture(&path("1798760700")).is_some());
        assert!(india.filename_capture(&path("1798760700")).is_none());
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
}
