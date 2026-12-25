use anyhow::{Context, Result, bail};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct FrameFile {
    pub idx: i64,
    pub ts_ms: i64,
    pub path: PathBuf,
}

pub fn frame_positions(duration: f64) -> Vec<f64> {
    if duration < 3.0 {
        vec![0.5]
    } else {
        vec![0.2, 0.5, 0.8]
    }
}

pub fn duration_secs(path: &Path) -> Result<f64> {
    let ffprobe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=nw=1:nk=1",
        ])
        .arg(path)
        .output();
    let probe_err = match ffprobe {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(v) = text.lines().find_map(|l| l.trim().parse::<f64>().ok())
                && v.is_finite()
                && v > 0.0
            {
                return Ok(v);
            }
            "ffprobe returned no valid duration".to_string()
        }
        Ok(out) => format!(
            "ffprobe failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ),
        Err(e) => format!("ffprobe unavailable: {e}"),
    };
    match mp4_duration(path) {
        Some(v) if v > 0.0 => Ok(v),
        _ => bail!("{probe_err}; mp4 mvhd fallback found no duration"),
    }
}

fn read_u32_be(data: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(..4)?.try_into().ok()?))
}

fn read_u64_be(data: &[u8]) -> Option<u64> {
    Some(u64::from_be_bytes(data.get(..8)?.try_into().ok()?))
}

struct MvhdInfo {
    duration_secs: Option<f64>,
    creation_secs: Option<u64>,
}

fn parse_mvhd_payload(payload: &[u8]) -> Option<MvhdInfo> {
    let version = *payload.first()?;
    let (creation, timescale, duration) = if version == 1 {
        (
            read_u64_be(payload.get(4..12)?)?,
            read_u32_be(payload.get(20..24)?)? as f64,
            read_u64_be(payload.get(24..32)?)? as f64,
        )
    } else {
        (
            u64::from(read_u32_be(payload.get(4..8)?)?),
            read_u32_be(payload.get(12..16)?)? as f64,
            read_u32_be(payload.get(16..20)?)? as f64,
        )
    };
    let duration_secs = if timescale != 0.0 && duration != 0.0 {
        Some(duration / timescale)
    } else {
        None
    };
    Some(MvhdInfo {
        duration_secs,
        creation_secs: creation.checked_sub(2_082_844_800),
    })
}

fn scan_boxes<R: Read + Seek>(
    file: &mut R,
    mut pos: u64,
    end: u64,
    want_mvhd: bool,
) -> Option<MvhdInfo> {
    while pos + 8 <= end {
        file.seek(SeekFrom::Start(pos)).ok()?;
        let mut hdr = [0u8; 8];
        file.read_exact(&mut hdr).ok()?;
        let size32 = u32::from_be_bytes(hdr[0..4].try_into().ok()?);
        let kind = &hdr[4..8];
        let mut header_len = 8u64;
        let size = if size32 == 1 {
            let mut ext = [0u8; 8];
            file.read_exact(&mut ext).ok()?;
            header_len = 16;
            u64::from_be_bytes(ext)
        } else if size32 == 0 {
            end - pos
        } else {
            size32 as u64
        };
        if size < header_len || pos + size > end {
            return None;
        }
        let payload_pos = pos + header_len;
        let payload_len = (size - header_len).min(usize::MAX as u64) as usize;
        if want_mvhd {
            if kind == b"mvhd" {
                let mut payload = vec![0u8; payload_len.min(32)];
                file.read_exact(&mut payload).ok()?;
                return parse_mvhd_payload(&payload);
            }
        } else if kind == b"moov" {
            return scan_boxes(file, payload_pos, pos + size, true);
        }
        pos += size;
    }
    None
}

pub const DEDUP_FRAME_WIDTH: u32 = 256;

/// Extract aspect-preserving keyframes for video dedup (cached beside embed frames).
pub fn extract_dedup_frames(
    path: &Path,
    hash: &str,
    frames_dir: &Path,
    duration: f64,
) -> Result<Vec<FrameFile>> {
    let dir = frames_dir.join(hash);
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("create frame cache {}", dir.display()))?;
    let positions = frame_positions(duration);
    let mut out = Vec::with_capacity(positions.len());
    for (i, pos) in positions.iter().enumerate() {
        let idx = i as i64;
        let ts_ms = (duration * pos * 1000.0).round() as i64;
        let frame_path = dir.join(format!("d-{i}-{DEDUP_FRAME_WIDTH}.jpg"));
        if !frame_path.exists() || std::fs::metadata(&frame_path)?.len() == 0 {
            let ts = format!("{:.3}", duration * pos);
            let vf = format!("scale={DEDUP_FRAME_WIDTH}:-2");
            let tmp = dir.join(format!(
                ".d-{i}-{DEDUP_FRAME_WIDTH}.sift-tmp-{}.jpg",
                std::process::id()
            ));
            let output = Command::new("ffmpeg")
                .args(["-v", "error", "-ss", &ts, "-i"])
                .arg(path)
                .args(["-frames:v", "1", "-vf", &vf, "-q:v", "2", "-y"])
                .arg(&tmp)
                .output()
                .with_context(|| "run ffmpeg (is it installed?)")?;
            if !output.status.success() {
                let _ = std::fs::remove_file(&tmp);
                bail!(
                    "ffmpeg dedup frame {i} failed: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                );
            }
            if !tmp.exists() || std::fs::metadata(&tmp)?.len() == 0 {
                let _ = std::fs::remove_file(&tmp);
                bail!("ffmpeg produced no dedup frame for {i}");
            }
            crate::fsutil::sync_file(&tmp)?;
            std::fs::rename(&tmp, &frame_path)?;
        }
        out.push(FrameFile {
            idx,
            ts_ms,
            path: frame_path,
        });
    }
    Ok(out)
}

pub fn mp4_duration(path: &Path) -> Option<f64> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    scan_boxes(&mut file, 0, len, false)?.duration_secs
}

/// MP4/MOV `mvhd` creation time as Unix seconds, when present and plausible.
pub fn mp4_creation_secs(path: &Path) -> Option<u64> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let info = scan_boxes(&mut file, 0, len, false)?;
    info.creation_secs.filter(|&s| s > 0)
}

pub fn extract_frames(
    path: &Path,
    hash: &str,
    frames_dir: &Path,
    size: u32,
    duration: f64,
) -> Result<Vec<FrameFile>> {
    let dir = frames_dir.join(hash);
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("create frame cache {}", dir.display()))?;
    let positions = frame_positions(duration);
    let mut out = Vec::with_capacity(positions.len());
    for (i, pos) in positions.iter().enumerate() {
        let idx = i as i64;
        let ts_ms = (duration * pos * 1000.0).round() as i64;
        let frame_path = dir.join(format!("{i}-{size}.jpg"));
        if !frame_path.exists() || std::fs::metadata(&frame_path)?.len() == 0 {
            let ts = format!("{:.3}", duration * pos);
            let vf = format!(
                "scale={size}:{size}:force_original_aspect_ratio=increase,crop={size}:{size}"
            );
            let tmp = dir.join(format!(".{i}-{size}.sift-tmp-{}.jpg", std::process::id()));
            let output = Command::new("ffmpeg")
                .args(["-v", "error", "-ss", &ts, "-i"])
                .arg(path)
                .args(["-frames:v", "1", "-vf", &vf, "-q:v", "2", "-y"])
                .arg(&tmp)
                .output()
                .with_context(|| "run ffmpeg (is it installed?)")?;
            if !output.status.success() {
                let _ = std::fs::remove_file(&tmp);
                bail!(
                    "ffmpeg frame {i} failed: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                );
            }
            if !tmp.exists() || std::fs::metadata(&tmp)?.len() == 0 {
                let _ = std::fs::remove_file(&tmp);
                bail!("ffmpeg produced no frame for {i}");
            }
            crate::fsutil::sync_file(&tmp)?;
            std::fs::rename(&tmp, &frame_path)?;
        }
        out.push(FrameFile {
            idx,
            ts_ms,
            path: frame_path,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&((payload.len() + 8) as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(payload);
        out
    }

    fn mvhd_v0(timescale: u32, duration: u32) -> Vec<u8> {
        let mut p = vec![0u8; 20];
        p[0] = 0;
        p[12..16].copy_from_slice(&timescale.to_be_bytes());
        p[16..20].copy_from_slice(&duration.to_be_bytes());
        boxed(b"mvhd", &p)
    }

    #[test]
    fn frame_positions_short_and_long() {
        assert_eq!(frame_positions(1.5), vec![0.5]);
        assert_eq!(frame_positions(2.99), vec![0.5]);
        assert_eq!(frame_positions(3.0), vec![0.2, 0.5, 0.8]);
        assert_eq!(frame_positions(60.0), vec![0.2, 0.5, 0.8]);
    }

    #[test]
    fn parses_mvhd_v0_and_v1() {
        let moov = boxed(b"moov", &mvhd_v0(1000, 12_500));
        let mut f = std::io::Cursor::new(moov);
        let len = f.get_ref().len() as u64;
        let d = scan_boxes(&mut f, 0, len, false).unwrap();
        assert!((d.duration_secs.unwrap() - 12.5).abs() < 1e-6);

        let mut p1 = vec![0u8; 32];
        p1[0] = 1;
        p1[20..24].copy_from_slice(&600u32.to_be_bytes());
        p1[24..32].copy_from_slice(&3000u64.to_be_bytes());
        let box1 = boxed(b"mvhd", &p1);
        let parsed = parse_mvhd_payload(&box1[8..]).unwrap();
        assert!((parsed.duration_secs.unwrap() - 5.0).abs() < 1e-6);

        let mut pc = vec![0u8; 32];
        pc[0] = 0;
        pc[4..8].copy_from_slice(&(1_700_000_000u32 + 2_082_844_800).to_be_bytes());
        pc[12..16].copy_from_slice(&1000u32.to_be_bytes());
        pc[16..20].copy_from_slice(&1000u32.to_be_bytes());
        let boxc = boxed(b"mvhd", &pc);
        let parsed = parse_mvhd_payload(&boxc[8..]).unwrap();
        assert_eq!(parsed.creation_secs, Some(1_700_000_000));
    }
}
