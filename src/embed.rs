use anyhow::{Context, Result, anyhow};
use open_clip_inference::VisionEmbedder;
use rayon::prelude::*;
use serde::Serialize;
use std::path::Path;
use std::time::Instant;

use crate::catalog::Catalog;
use crate::models::ensure_model;
use crate::signature::load_image;

#[derive(Debug, Serialize)]
pub struct EmbedError {
    pub path: String,
    pub stage: String,
    pub error: String,
}

#[derive(Debug, Serialize)]
pub struct EmbedReport {
    pub model: String,
    pub total_images: i64,
    pub already_embedded: i64,
    pub pending: usize,
    pub attempted: usize,
    pub embedded: usize,
    pub failed: usize,
    pub batches: usize,
    pub elapsed_ms: u128,
    pub errors: Vec<EmbedError>,
}

pub struct EmbedOptions {
    pub model: String,
    pub model_dir: std::path::PathBuf,
    pub limit: Option<usize>,
    pub batch_size: usize,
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

pub fn embed(cat: &mut Catalog, opts: &EmbedOptions) -> Result<EmbedReport> {
    if opts.batch_size == 0 {
        anyhow::bail!("--batch-size must be > 0");
    }
    let start = Instant::now();
    let total_images = cat.image_hash_count()?;
    let already_embedded = cat.embedding_count(&opts.model)?;
    let pending_all = cat.pending_images(&opts.model)?;
    let pending = pending_all.len();
    let selected: Vec<(String, String)> = match opts.limit {
        Some(n) => pending_all.into_iter().take(n).collect(),
        None => pending_all,
    };
    let mut report = EmbedReport {
        model: opts.model.clone(),
        total_images,
        already_embedded,
        pending,
        attempted: selected.len(),
        embedded: 0,
        failed: 0,
        batches: 0,
        elapsed_ms: 0,
        errors: Vec::new(),
    };
    if selected.is_empty() {
        report.elapsed_ms = start.elapsed().as_millis();
        return Ok(report);
    }

    let dir = ensure_model(&opts.model_dir, &opts.model)?;
    let embedder = VisionEmbedder::from_local_dir(&dir)
        .build()
        .map_err(|e| anyhow!("load vision model {}: {e}", dir.display()))?;

    for chunk in selected.chunks(opts.batch_size) {
        let decoded: Vec<(String, String, Result<image::DynamicImage>)> = chunk
            .par_iter()
            .map(|(hash, path)| {
                (
                    hash.clone(),
                    path.clone(),
                    load_image(Path::new(path)).with_context(|| format!("decode {path}")),
                )
            })
            .collect();

        let mut images = Vec::new();
        let mut hashes = Vec::new();
        let mut paths = Vec::new();
        for (hash, path, res) in decoded {
            match res {
                Ok(img) => {
                    images.push(img);
                    hashes.push(hash);
                    paths.push(path);
                }
                Err(e) => {
                    report.failed += 1;
                    report.errors.push(EmbedError {
                        path,
                        stage: "decode".into(),
                        error: format!("{e:#}"),
                    });
                }
            }
        }

        if !images.is_empty() {
            match embedder.embed_images(&images) {
                Ok(arr) => {
                    let mut items = Vec::with_capacity(hashes.len());
                    for (i, hash) in hashes.into_iter().enumerate() {
                        let row = arr.row(i);
                        let vec = normalize(row.iter().copied().collect());
                        items.push((hash, vec));
                    }
                    let n = items.len();
                    cat.put_embeddings(&opts.model, &items)?;
                    report.embedded += n;
                }
                Err(e) => {
                    report.failed += images.len();
                    let msg = format!("{e}");
                    for path in paths {
                        report.errors.push(EmbedError {
                            path,
                            stage: "infer".into(),
                            error: msg.clone(),
                        });
                    }
                }
            }
        }
        report.batches += 1;
    }
    report.elapsed_ms = start.elapsed().as_millis();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use crate::catalog::Catalog;
    use crate::models::model_dir;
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
    fn pending_images_skip_embedded_hashes() {
        let dir = tmpdir("pending");
        let root = dir.join("root");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.jpg"), b"not-real").unwrap();
        let out = dir.join("out");
        let mut cat = Catalog::open(&out.join("catalog.sqlite")).unwrap();
        // scan cannot hash media? it hashes any bytes
        let _ = scan(&mut cat, std::slice::from_ref(&root), None).unwrap();
        let pending = cat.pending_images("m").unwrap();
        assert_eq!(pending.len(), 1);
        let (hash, _) = pending[0].clone();
        cat.put_embeddings("m", &[(hash.clone(), vec![0.5, 0.5])])
            .unwrap();
        assert!(cat.pending_images("m").unwrap().is_empty());
        assert_eq!(cat.embedding_count("m").unwrap(), 1);
        assert_eq!(cat.embedding_count("other").unwrap(), 0);
        // f16 roundtrip stored 4 bytes
        let len: i64 = cat.raw_vector_len("m", &hash).unwrap();
        assert_eq!(len, 4);
        let _ = model_dir(&out, "x");
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }
}
