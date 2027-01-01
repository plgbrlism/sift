use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::plan::FileDateSource;

pub fn mp4_creation_secs(path: &Path) -> Option<u64> {
    let Ok(meta) = fs::metadata(path) else {
        return None;
    };
    let Ok(file) = File::open(path) else {
        return None;
    };
    let mut reader = Mp4Reader {
        file,
        budget: 1024 * 1024,
        creation_secs: None,
    };
    reader.parse_file(0, meta.len());
    reader.creation_secs
}

struct Mp4Reader {
    file: File,
    budget: u64,
    creation_secs: Option<u64>,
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

    fn parse_file(&mut self, start: u64, end: u64) {
        for b in self.boxes(start, end) {
            if &b.kind != b"moov" {
                continue;
            }
            for c in self.boxes(b.start, b.end) {
                if &c.kind == b"mvhd" {
                    self.read_mvhd(c);
                }
            }
        }
    }

    fn read_mvhd(&mut self, b: Bx) {
        let Some(raw) = self.payload(b) else { return };
        if raw.is_empty() {
            return;
        }
        let creation = if raw[0] == 1 {
            if raw.len() < 12 {
                return;
            }
            u64::from_be_bytes(raw[4..12].try_into().unwrap())
        } else {
            if raw.len() < 8 {
                return;
            }
            u64::from(u32::from_be_bytes(raw[4..8].try_into().unwrap()))
        };
        if creation > 2_082_844_800 {
            self.creation_secs = Some(creation - 2_082_844_800);
        }
    }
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
