use anyhow::{Context, Result, anyhow};
use open_clip_inference::VisionEmbedder;
use rayon::prelude::*;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::catalog::Catalog;
use crate::error::{ErrorCode, ErrorRecord, error_code};
use crate::models::ensure_model;
use crate::progress::Progress;
use crate::signature::load_image;
use crate::video::{duration_secs, extract_frames};

/// Decoded images are downscaled to at most this many pixels on a side before
/// batching; still above the model input size (256-384) but bounds memory for
/// huge photos/panoramas.
pub const EMBED_MAX_SIDE: u32 = 1024;
const DECODE_THREADS: usize = 2;

fn bound_image(img: image::DynamicImage) -> image::DynamicImage {
    if img.width() > EMBED_MAX_SIDE || img.height() > EMBED_MAX_SIDE {
        img.resize(
            EMBED_MAX_SIDE,
            EMBED_MAX_SIDE,
            image::imageops::FilterType::Triangle,
        )
    } else {
        img
    }
}

pub type EmbedError = ErrorRecord;

#[derive(Debug, Serialize)]
pub struct EmbedReport {
    pub model: String,
    pub total_media: i64,
    pub already_embedded: i64,
    pub pending: usize,
    pub attempted: usize,
    pub embedded: usize,
    pub images_embedded: usize,
    pub videos_embedded: usize,
    pub frames_embedded: usize,
    pub failed: usize,
    pub skipped_missing: usize,
    pub batches: usize,
    pub elapsed_ms: u128,
    pub errors: Vec<EmbedError>,
}

pub struct EmbedOptions {
    pub model: String,
    pub model_dir: PathBuf,
    pub frames_dir: PathBuf,
    pub state: PathBuf,
    pub limit: Option<usize>,
    pub batch_size: usize,
}

fn write_manifest(state: &Path, report: &EmbedReport) -> Result<()> {
    let manifest = state.join("manifests").join("embed.json");
    crate::fsutil::atomic_write(
        &manifest,
        format!("{}\n", serde_json::to_string_pretty(report)?).as_bytes(),
    )?;
    Ok(())
}

struct FrameImage {
    idx: i64,
    ts_ms: i64,
    img: image::DynamicImage,
}

struct ItemSlot {
    hash: String,
    path: String,
    kind: String,
    frames: Vec<(i64, i64, Vec<f32>)>,
}

fn normalize(mut v: Vec<f32>) -> Vec<f32> {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        for x in &mut v {
            *x /= norm;
        }
    }
    v
}

/// Embed arbitrary image/video files (used for taxonomy prototype examples).
pub fn embed_files(
    model_id: &str,
    model_base: &Path,
    frames_dir: &Path,
    paths: &[PathBuf],
) -> Result<Vec<Vec<f32>>> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let dir = ensure_model(model_base, model_id)?;
    let embedder = VisionEmbedder::from_local_dir(&dir)
        .with_memory_pattern(false)
        .build()
        .map_err(|e| anyhow!("load vision model {}: {e}", dir.display()))?;
    let model_size = embedder.config.model_cfg.vision_cfg.image_size;
    let mut out = Vec::with_capacity(paths.len());
    for chunk in paths.chunks(8) {
        let mut images = Vec::new();
        let mut owners: Vec<usize> = Vec::new();
        for (item_idx, path) in chunk.iter().enumerate() {
            let (_, kind) = crate::media::classify_path(path)
                .ok_or_else(|| anyhow!("unsupported example media {}", path.display()))?;
            let kind_str = kind.as_str();
            let hash = if kind_str == "video" {
                crate::scan::hash_file(path).with_context(|| format!("hash {}", path.display()))?
            } else {
                String::new()
            };
            let pstr = path.to_string_lossy().into_owned();
            let frames = decode_item(&hash, &pstr, kind_str, frames_dir, model_size)
                .with_context(|| format!("decode example {}", path.display()))?;
            for f in frames {
                images.push(f.img);
                owners.push(item_idx);
            }
        }
        let arr = embedder
            .embed_images(&images)
            .map_err(|e| anyhow!("embed examples: {e}"))?;
        let mut per: Vec<Vec<(i64, i64, Vec<f32>)>> = vec![Vec::new(); chunk.len()];
        for (i, &item_idx) in owners.iter().enumerate() {
            let row = arr.row(i);
            let vec = normalize(row.iter().copied().collect());
            per[item_idx].push((0, 0, vec));
        }
        for frames in per {
            if frames.is_empty() {
                anyhow::bail!("example produced no embedding");
            }
            out.push(mean_vector(&frames));
        }
    }
    Ok(out)
}

fn mean_vector(frames: &[(i64, i64, Vec<f32>)]) -> Vec<f32> {
    let Some((_, _, first)) = frames.first() else {
        return Vec::new();
    };
    let mut mean = vec![0.0f32; first.len()];
    for (_, _, v) in frames {
        for (m, x) in mean.iter_mut().zip(v.iter()) {
            *m += *x;
        }
    }
    let n = frames.len() as f32;
    for m in &mut mean {
        *m /= n;
    }
    normalize(mean)
}

fn decode_item(
    hash: &str,
    path: &str,
    kind: &str,
    frames_dir: &Path,
    model_size: u32,
) -> Result<Vec<FrameImage>> {
    if kind == "video" {
        let p = Path::new(path);
        let duration = duration_secs(p)?;
        let files = extract_frames(p, hash, frames_dir, model_size, duration)?;
        let mut frames = Vec::with_capacity(files.len());
        for f in files {
            let img = load_image(&f.path)
                .with_context(|| format!("decode cached frame {}", f.path.display()))?;
            frames.push(FrameImage {
                idx: f.idx,
                ts_ms: f.ts_ms,
                img,
            });
        }
        Ok(frames)
    } else {
        let img = bound_image(load_image(Path::new(path))?);
        Ok(vec![FrameImage {
            idx: 0,
            ts_ms: 0,
            img,
        }])
    }
}

pub fn embed(cat: &mut Catalog, opts: &EmbedOptions, progress: &Progress) -> Result<EmbedReport> {
    progress.check_cancel()?;
    if opts.batch_size == 0 {
        anyhow::bail!("--batch-size must be > 0");
    }
    let start = Instant::now();
    let total_media = cat.media_hash_count()?;
    let already_embedded = cat.embedding_count(&opts.model)?;
    let pending_all = cat.pending_media(&opts.model)?;
    let pending = pending_all.len();
    let mut available: Vec<(String, String, String)> = Vec::with_capacity(pending);
    let mut skipped_missing = 0usize;
    for item in pending_all {
        if Path::new(&item.1).is_file() {
            available.push(item);
        } else {
            skipped_missing += 1;
        }
    }
    let selected: Vec<(String, String, String)> = match opts.limit {
        Some(n) => available.into_iter().take(n).collect(),
        None => available,
    };
    let mut report = EmbedReport {
        model: opts.model.clone(),
        total_media,
        already_embedded,
        pending,
        attempted: selected.len(),
        embedded: 0,
        images_embedded: 0,
        videos_embedded: 0,
        frames_embedded: 0,
        failed: 0,
        skipped_missing,
        batches: 0,
        elapsed_ms: 0,
        errors: Vec::new(),
    };
    if selected.is_empty() {
        report.elapsed_ms = start.elapsed().as_millis();
        write_manifest(&opts.state, &report)?;
        return Ok(report);
    }

    let dir = ensure_model(&opts.model_dir, &opts.model)?;
    let embedder = VisionEmbedder::from_local_dir(&dir)
        .with_memory_pattern(false)
        .build()
        .map_err(|e| anyhow!("load vision model {}: {e}", dir.display()))?;
    let model_size = embedder.config.model_cfg.vision_cfg.image_size;
    let decode_pool = rayon::ThreadPoolBuilder::new()
        .num_threads(DECODE_THREADS)
        .build()
        .ok();
    progress.set_phase("embed", selected.len() as u64, "media");

    for chunk in selected.chunks(opts.batch_size) {
        let frames_before = report.frames_embedded;
        let failed_before = report.failed;
        let decode_chunk = || {
            chunk
                .par_iter()
                .map(|(hash, path, kind)| {
                    (
                        hash.clone(),
                        path.clone(),
                        kind.clone(),
                        decode_item(hash, path, kind, &opts.frames_dir, model_size),
                    )
                })
                .collect::<Vec<_>>()
        };
        let decoded: Vec<(String, String, String, Result<Vec<FrameImage>>)> = match &decode_pool {
            Some(pool) => pool.install(decode_chunk),
            None => decode_chunk(),
        };

        let mut slots: Vec<ItemSlot> = Vec::with_capacity(decoded.len());
        let mut images: Vec<image::DynamicImage> = Vec::new();
        let mut frame_slots: Vec<(usize, i64, i64)> = Vec::new();
        for (hash, path, kind, res) in decoded {
            match res {
                Ok(frames) => {
                    let slot_idx = slots.len();
                    for f in frames {
                        frame_slots.push((slot_idx, f.idx, f.ts_ms));
                        images.push(f.img);
                    }
                    slots.push(ItemSlot {
                        hash,
                        path,
                        kind,
                        frames: Vec::new(),
                    });
                }
                Err(e) => {
                    report.failed += 1;
                    let stage = if kind == "video" { "video" } else { "decode" };
                    report.errors.push(EmbedError::new(
                        error_code(&e),
                        stage,
                        path,
                        format!("{e:#}"),
                    ));
                }
            }
        }

        if images.is_empty() {
            report.batches += 1;
            progress.inc(chunk.len() as u64);
            progress.add_failed((report.failed - failed_before) as u64);
            continue;
        }

        match embedder.embed_images(&images) {
            Ok(arr) => {
                for (i, &(slot_idx, idx, ts_ms)) in frame_slots.iter().enumerate() {
                    let row = arr.row(i);
                    let vec = normalize(row.iter().copied().collect());
                    slots[slot_idx].frames.push((idx, ts_ms, vec));
                }
                let mut embeddings: Vec<(String, Vec<f32>)> = Vec::new();
                for slot in &slots {
                    if slot.frames.is_empty() {
                        continue;
                    }
                    if slot.kind == "video" {
                        let mean = mean_vector(&slot.frames);
                        cat.put_frame_embeddings(&opts.model, &slot.hash, &slot.frames)?;
                        embeddings.push((slot.hash.clone(), mean));
                        report.videos_embedded += 1;
                        report.frames_embedded += slot.frames.len();
                    } else {
                        embeddings.push((slot.hash.clone(), slot.frames[0].2.clone()));
                        report.images_embedded += 1;
                    }
                }
                report.embedded += embeddings.len();
                cat.put_embeddings(&opts.model, &embeddings)?;
            }
            Err(e) => {
                let msg = format!("{e}");
                for slot in slots {
                    report.failed += 1;
                    report.errors.push(EmbedError::new(
                        ErrorCode::Io,
                        "infer",
                        slot.path,
                        msg.clone(),
                    ));
                }
            }
        }
        report.batches += 1;
        progress.inc(chunk.len() as u64);
        progress.add_frames((report.frames_embedded - frames_before) as u64);
        progress.add_failed((report.failed - failed_before) as u64);
    }
    report.elapsed_ms = start.elapsed().as_millis();
    write_manifest(&opts.state, &report)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use crate::catalog::Catalog;
    use crate::progress::Progress;
    use crate::scan::scan;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmpdir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sift-embed-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn bound_image_caps_large_side_and_preserves_aspect() {
        let big = image::DynamicImage::ImageRgb8(image::RgbImage::new(2400, 1200));
        let bounded = super::bound_image(big);
        assert!(bounded.width() <= super::EMBED_MAX_SIDE);
        assert!(bounded.height() <= super::EMBED_MAX_SIDE);
        assert_eq!(bounded.width(), 1024);
        assert_eq!(bounded.height(), 512);
        let small = image::DynamicImage::ImageRgb8(image::RgbImage::new(300, 200));
        let same = super::bound_image(small);
        assert_eq!((same.width(), same.height()), (300, 200));
    }

    #[test]
    fn embed_skips_missing_files_and_leaves_them_pending() {
        let dir = tmpdir("missing");
        let root = dir.join("root");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.jpg"), b"not-real").unwrap();
        let out = dir.join("out");
        let mut cat = Catalog::open(&out.join("catalog.sqlite")).unwrap();
        let _ = scan(
            &mut cat,
            std::slice::from_ref(&root),
            None,
            &Progress::noop(),
        )
        .unwrap();
        fs::remove_file(root.join("a.jpg")).unwrap();
        let report = super::embed(
            &mut cat,
            &super::EmbedOptions {
                model: "m".into(),
                model_dir: dir.join("models"),
                frames_dir: dir.join("frames"),
                state: out.clone(),
                limit: None,
                batch_size: 4,
            },
            &Progress::noop(),
        )
        .unwrap();
        assert_eq!(report.pending, 1);
        assert_eq!(report.skipped_missing, 1);
        assert_eq!(report.attempted, 0);
        assert_eq!(report.embedded, 0);
        assert_eq!(report.errors.len(), 0);
        assert_eq!(cat.pending_media("m").unwrap().len(), 1);
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn pending_images_skip_embedded_hashes() {
        let dir = tmpdir("pending");
        let root = dir.join("root");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.jpg"), b"not-real").unwrap();
        let out = dir.join("out");
        let mut cat = Catalog::open(&out.join("catalog.sqlite")).unwrap();
        let _ = scan(
            &mut cat,
            std::slice::from_ref(&root),
            None,
            &Progress::noop(),
        )
        .unwrap();
        let pending = cat.pending_images("m").unwrap();
        assert_eq!(pending.len(), 1);
        let (hash, _) = pending[0].clone();
        cat.put_embeddings("m", &[(hash.clone(), vec![0.5, 0.5])])
            .unwrap();
        assert!(cat.pending_images("m").unwrap().is_empty());
        assert_eq!(cat.embedding_count("m").unwrap(), 1);
        assert_eq!(cat.embedding_count("other").unwrap(), 0);
        let len: i64 = cat.raw_vector_len("m", &hash).unwrap();
        assert_eq!(len, 4);
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn pending_media_includes_images_and_videos() {
        let dir = tmpdir("media");
        let root = dir.join("root");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.jpg"), b"img").unwrap();
        fs::write(root.join("b.mp4"), b"vid").unwrap();
        let out = dir.join("out");
        let mut cat = Catalog::open(&out.join("catalog.sqlite")).unwrap();
        let _ = scan(
            &mut cat,
            std::slice::from_ref(&root),
            None,
            &Progress::noop(),
        )
        .unwrap();
        let pending = cat.pending_media("m").unwrap();
        assert_eq!(pending.len(), 2);
        assert_eq!(cat.media_hash_count().unwrap(), 2);
        let kinds: Vec<&str> = pending.iter().map(|(_, _, k)| k.as_str()).collect();
        assert!(kinds.contains(&"image"));
        assert!(kinds.contains(&"video"));
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn mean_vector_is_normalized() {
        let frames = vec![(0, 0, vec![1.0, 0.0]), (1, 1000, vec![0.0, 1.0])];
        let m = super::mean_vector(&frames);
        assert!((m[0] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-5);
        assert!((m[1] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-5);
    }
}
