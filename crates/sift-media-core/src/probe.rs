use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use exif::{In, Reader, Tag, Value};

use crate::media::Kind;
use crate::plan::FileDateSource;

#[derive(Debug, Clone, Default)]
pub struct MediaFacts {
    pub make: Option<String>,
    pub model: Option<String>,
    pub gps: Option<(f64, f64)>,
}

fn strip(value: &str) -> String {
    value
        .trim_matches(|c: char| c.is_whitespace() || c == '\0')
        .to_string()
}

fn exif_ascii(exif: &exif::Exif, tag: Tag) -> Option<String> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    let Value::Ascii(values) = &field.value else {
        return None;
    };
    let text = std::str::from_utf8(values.first()?).ok()?;
    let text = strip(text);
    (!text.is_empty()).then_some(text)
}

fn rationals(value: &Value) -> Option<Vec<f64>> {
    let Value::Rational(values) = value else {
        return None;
    };
    let mut out = Vec::new();
    for r in values {
        if r.denom == 0 {
            return None;
        }
        out.push(r.num as f64 / r.denom as f64);
    }
    Some(out)
}

fn exif_gps(exif: &exif::Exif) -> Option<(f64, f64)> {
    let coord = |tag: Tag| -> Option<f64> {
        let field = exif.get_field(tag, In::PRIMARY)?;
        let v = rationals(&field.value)?;
        if v.len() < 3 {
            return None;
        }
        Some(v[0] + v[1] / 60.0 + v[2] / 3600.0)
    };
    let mut lat = coord(Tag::GPSLatitude)?;
    let mut lon = coord(Tag::GPSLongitude)?;
    let lat_ref = exif
        .get_field(Tag::GPSLatitudeRef, In::PRIMARY)
        .and_then(|f| {
            if let Value::Ascii(v) = &f.value {
                v.first()
                    .and_then(|b| std::str::from_utf8(b).ok())
                    .map(|s| s.trim().to_string())
            } else {
                None
            }
        });
    let lon_ref = exif
        .get_field(Tag::GPSLongitudeRef, In::PRIMARY)
        .and_then(|f| {
            if let Value::Ascii(v) = &f.value {
                v.first()
                    .and_then(|b| std::str::from_utf8(b).ok())
                    .map(|s| s.trim().to_string())
            } else {
                None
            }
        });
    if lat_ref.as_deref().is_some_and(|s| s.starts_with('S')) {
        lat = -lat;
    }
    if lon_ref.as_deref().is_some_and(|s| s.starts_with('W')) {
        lon = -lon;
    }
    valid_gps(lat, lon)
}

pub fn valid_gps(lat: f64, lon: f64) -> Option<(f64, f64)> {
    if !lat.is_finite() || !lon.is_finite() {
        return None;
    }
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    if lat == 0.0 && lon == 0.0 {
        return None;
    }
    Some((lat, lon))
}

fn read_exif(path: &Path) -> Option<exif::Exif> {
    let file = File::open(path).ok()?;
    let mut reader = std::io::BufReader::new(file);
    Reader::new().read_from_container(&mut reader).ok()
}

fn iso6709(text: &str) -> Option<(f64, f64)> {
    let s = strip(text);
    let bytes = s.as_bytes();
    let mut i = 0;
    if !matches!(bytes.first(), Some(b'+') | Some(b'-')) {
        return None;
    }
    let start = i;
    i += 1;
    while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
        i += 1;
    }
    let lat = s[start..i].parse::<f64>().ok()?;
    if i >= bytes.len() || !matches!(bytes[i], b'+' | b'-') {
        return None;
    }
    let lon_start = i;
    i += 1;
    while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
        i += 1;
    }
    let lon = s[lon_start..i].parse::<f64>().ok()?;
    valid_gps(lat, lon)
}

struct Mp4Reader {
    file: File,
    budget: u64,
    tags: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Copy)]
struct Bx {
    kind: [u8; 4],
    start: u64,
    end: u64,
}

impl Mp4Reader {
    fn boxes(&mut self, mut pos: u64, end: u64) -> Vec<Bx> {
        let mut out = Vec::new();
        while end.saturating_sub(pos) >= 8 {
            if self.file.seek(SeekFrom::Start(pos)).is_err() {
                break;
            }
            let mut head = [0u8; 8];
            if self.file.read_exact(&mut head).is_err() {
                break;
            }
            let mut size = u32::from_be_bytes(head[0..4].try_into().unwrap()) as u64;
            let kind = [head[4], head[5], head[6], head[7]];
            let mut start = pos + 8;
            if size == 1 {
                let mut ext = [0u8; 8];
                if self.file.read_exact(&mut ext).is_err() {
                    break;
                }
                size = u64::from_be_bytes(ext);
                start = pos + 16;
                if size < 16 {
                    break;
                }
            } else if size == 0 {
                size = end - pos;
            } else if size < 8 {
                break;
            }
            if pos + size > end {
                break;
            }
            out.push(Bx {
                kind,
                start,
                end: pos + size,
            });
            pos += size;
        }
        out
    }

    fn payload(&mut self, b: Bx) -> Option<Vec<u8>> {
        let len = b.end.checked_sub(b.start)?;
        if len > self.budget {
            return None;
        }
        self.budget -= len;
        let mut data = vec![0u8; usize::try_from(len).ok()?];
        self.file.seek(SeekFrom::Start(b.start)).ok()?;
        self.file.read_exact(&mut data).ok()?;
        Some(data)
    }

    fn parse_file(&mut self, path: &Path) {
        let Ok(meta) = fs::metadata(path) else { return };
        let Ok(file) = File::open(path) else { return };
        self.file = file;
        let len = meta.len();
        let top = self.boxes(0, len);
        for b in top {
            if &b.kind != b"moov" {
                continue;
            }
            let children = self.boxes(b.start, b.end);
            for c in children {
                if &c.kind == b"udta" {
                    self.read_udta(c);
                } else if &c.kind == b"meta" {
                    self.read_meta(c);
                }
            }
        }
    }

    fn read_udta(&mut self, b: Bx) {
        for c in self.boxes(b.start, b.end) {
            if matches!(&c.kind, b"\xA9xyz" | b"\xA9mak" | b"\xA9mod") {
                if let Some(raw) = self.payload(c) {
                    if raw.len() >= 4 {
                        let len = u16::from_be_bytes([raw[0], raw[1]]) as usize;
                        if raw.len() >= 4 + len {
                            if let Ok(s) = std::str::from_utf8(&raw[4..4 + len]) {
                                let key = if c.kind[0] == 0xA9 {
                                    format!("\u{a9}{}", String::from_utf8_lossy(&c.kind[1..]))
                                } else {
                                    String::from_utf8_lossy(&c.kind).to_string()
                                };
                                self.tags.entry(key).or_insert_with(|| s.to_string());
                            }
                        }
                    }
                }
            } else if &c.kind == b"meta" {
                self.read_meta(c);
            }
        }
    }

    fn read_meta(&mut self, b: Bx) {
        let mut start = b.start;
        let children_guess = self.boxes(start, b.end);
        let is_qt = children_guess
            .first()
            .is_some_and(|c| matches!(&c.kind, b"hdlr" | b"keys" | b"ilst"));
        let children = if is_qt {
            children_guess
        } else {
            start += 4;
            self.boxes(start, b.end)
        };
        let mut names: Option<Vec<String>> = None;
        let mut ilst: Option<Vec<u8>> = None;
        for c in children {
            if &c.kind == b"keys" {
                if let Some(raw) = self.payload(c) {
                    names = Some(self.parse_keys(&raw));
                }
            } else if &c.kind == b"ilst" {
                ilst = self.payload(c);
            }
        }
        if let Some(raw) = ilst {
            self.read_ilst(&raw, names.as_deref());
        }
    }

    fn parse_keys(&self, raw: &[u8]) -> Vec<String> {
        let mut out = Vec::new();
        if raw.len() < 8 {
            return out;
        }
        let count = u32::from_be_bytes(raw[4..8].try_into().unwrap()) as usize;
        let mut pos = 8usize;
        while out.len() < count && pos + 8 <= raw.len() {
            let size = u32::from_be_bytes(raw[pos..pos + 4].try_into().unwrap()) as usize;
            if size < 8 || pos + size > raw.len() {
                break;
            }
            out.push(String::from_utf8_lossy(&raw[pos + 8..pos + size]).to_string());
            pos += size;
        }
        out
    }

    fn read_ilst(&mut self, raw: &[u8], names: Option<&[String]>) {
        let mut pos = 0usize;
        while pos + 8 <= raw.len() {
            let size = u32::from_be_bytes(raw[pos..pos + 4].try_into().unwrap()) as usize;
            if size < 8 || pos + size > raw.len() {
                break;
            }
            let kind = &raw[pos + 4..pos + 8];
            let name = if let Some(names) = names {
                let idx = u32::from_be_bytes(kind.try_into().unwrap()) as usize;
                idx.checked_sub(1).and_then(|i| names.get(i)).cloned()
            } else {
                Some(String::from_utf8_lossy(kind).to_string())
            };
            if let Some(name) = name {
                let mut p = pos + 8;
                while p + 8 <= pos + size {
                    let inner_size = u32::from_be_bytes(raw[p..p + 4].try_into().unwrap()) as usize;
                    if inner_size < 8 || p + inner_size > pos + size {
                        break;
                    }
                    if &raw[p + 4..p + 8] == b"data" && inner_size >= 16 {
                        let dtype = u32::from_be_bytes(raw[p + 8..p + 12].try_into().unwrap());
                        if dtype == 1 {
                            let text =
                                String::from_utf8_lossy(&raw[p + 16..p + inner_size]).to_string();
                            self.tags.entry(name.clone()).or_insert(text);
                        }
                    }
                    p += inner_size;
                }
            }
            pos += size;
        }
    }
}

fn mp4_tags(path: &Path) -> std::collections::BTreeMap<String, String> {
    let mut r = Mp4Reader {
        file: match File::open(path) {
            Ok(f) => f,
            Err(_) => return Default::default(),
        },
        budget: 4 * 1024 * 1024,
        tags: Default::default(),
    };
    r.parse_file(path);
    r.tags
}

pub fn media_facts(path: &Path, kind: Kind) -> MediaFacts {
    match kind {
        Kind::Image => {
            let Some(exif) = read_exif(path) else {
                return MediaFacts::default();
            };
            MediaFacts {
                make: exif_ascii(&exif, Tag::Make),
                model: exif_ascii(&exif, Tag::Model),
                gps: exif_gps(&exif),
            }
        }
        Kind::Video => {
            let tags = mp4_tags(path);
            let camera = [
                ("com.apple.quicktime.make", "com.apple.quicktime.model"),
                ("com.android.manufacturer", "com.android.model"),
                ("\u{a9}mak", "\u{a9}mod"),
            ]
            .iter()
            .find_map(|(mk, md)| {
                let make = tags.get(*mk).map(|s| strip(s)).unwrap_or_default();
                let model = tags.get(*md).map(|s| strip(s)).unwrap_or_default();
                (!make.is_empty() || !model.is_empty()).then_some((make, model))
            });
            let gps = ["\u{a9}xyz", "com.apple.quicktime.location.ISO6709"]
                .iter()
                .find_map(|key| tags.get(*key).and_then(|s| iso6709(s)));
            MediaFacts {
                make: camera
                    .as_ref()
                    .map(|c| c.0.clone())
                    .filter(|s| !s.is_empty()),
                model: camera
                    .as_ref()
                    .map(|c| c.1.clone())
                    .filter(|s| !s.is_empty()),
                gps,
            }
        }
    }
}

pub fn png_readable(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut head = [0u8; 33];
    if file.read_exact(&mut head).is_err() {
        return false;
    }
    if &head[..8] != b"\x89PNG\r\n\x1a\n" || &head[12..16] != b"IHDR" {
        return false;
    }
    let width = u32::from_be_bytes(head[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(head[20..24].try_into().unwrap());
    width > 0 && height > 0
}

pub fn file_time_date(
    policy: &crate::date_policy::DatePolicy,
    path: &Path,
    source: FileDateSource,
) -> (Option<(String, String)>, bool) {
    let Ok(meta) = fs::metadata(path) else {
        return (None, false);
    };
    let instant = |t: std::io::Result<std::time::SystemTime>| -> Option<i64> {
        let d = t.ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
        i64::try_from(d.as_secs()).ok()
    };
    let mut fell_back = false;
    if source == FileDateSource::Created {
        if let Some(secs) = instant(meta.created()) {
            if let Some(v) = policy.local_datetime(secs) {
                return (Some(v), false);
            }
        }
        fell_back = true;
    }
    let secs = instant(meta.modified());
    let value = secs.and_then(|s| policy.local_datetime(s));
    (value, fell_back)
}
