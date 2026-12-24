use anyhow::{Context, Result, anyhow, bail};
use open_clip_inference::TextEmbedder;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::PathBuf;
use std::time::{Instant, UNIX_EPOCH};
use walkdir::WalkDir;

use crate::catalog::Catalog;
use crate::models::ensure_model;
use crate::progress::Progress;
use crate::taxonomy::{self, Category};

#[derive(Debug, Serialize)]
pub struct ClassifyError {
    pub path: String,
    pub stage: String,
    pub error: String,
}

#[derive(Debug, Serialize)]
pub struct ClassifiedItem {
    pub hash: String,
    pub category: String,
    pub score: f32,
    pub margin: f32,
    pub source: String,
}

#[derive(Debug, Serialize)]
pub struct ClassifyReport {
    pub taxonomy: String,
    pub taxonomy_hash: String,
    pub model: String,
    pub total_embedded: usize,
    pub already_classified: i64,
    pub pending: usize,
    pub classified: usize,
    pub unknown: usize,
    pub counts: BTreeMap<String, usize>,
    pub items: Vec<ClassifiedItem>,
    pub errors: Vec<ClassifyError>,
    pub elapsed_ms: u128,
}

pub struct ClassifyOptions {
    pub taxonomy: PathBuf,
    pub model: String,
    pub model_dir: PathBuf,
    pub frames_dir: PathBuf,
    pub out: PathBuf,
}

struct PreparedCategory {
    cat: Category,
    prompt_vecs: Vec<Vec<f32>>,
    proto: Option<Vec<f32>>,
    mode: String,
}

#[derive(serde::Deserialize)]
struct ModelScales {
    #[serde(default = "one")]
    logit_scale: f32,
    #[serde(default)]
    logit_bias: f32,
    activation_function: Option<String>,
}

fn one() -> f32 {
    1.0
}

fn normalize(v: &[f32]) -> Vec<f32> {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        v.iter().map(|x| x / norm).collect()
    } else {
        v.to_vec()
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

fn text_hash(text: &str) -> String {
    blake3::hash(text.as_bytes()).to_hex().to_string()
}

fn collect_example_files(category: &Category) -> Result<Vec<PathBuf>> {
    let mut files = BTreeSet::new();
    for p in &category.examples {
        if p.is_file() {
            if crate::media::classify_path(p).is_none() {
                bail!(
                    "category {:?}: example file {} is not supported media",
                    category.name,
                    p.display()
                );
            }
            files.insert(p.clone());
        } else if p.is_dir() {
            for entry in WalkDir::new(p).follow_links(false) {
                let entry = entry.with_context(|| format!("walk example {}", p.display()))?;
                if entry.file_type().is_file()
                    && crate::media::classify_path(entry.path()).is_some()
                {
                    files.insert(entry.path().to_path_buf());
                }
            }
        } else {
            bail!(
                "category {:?}: example path does not exist: {}",
                category.name,
                p.display()
            );
        }
    }
    if files.is_empty() {
        bail!(
            "category {:?}: examples contain no supported media",
            category.name
        );
    }
    Ok(files.into_iter().collect())
}

fn prototype_cache_key(files: &[PathBuf]) -> Result<String> {
    let mut h = blake3::Hasher::new();
    h.update(b"taxonomy-prototype-v1\n");
    for p in files {
        let meta = fs::metadata(p).with_context(|| format!("metadata {}", p.display()))?;
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        h.update(p.to_string_lossy().as_bytes());
        h.update(b"\0");
        h.update(meta.len().to_string().as_bytes());
        h.update(b"\0");
        h.update(mtime.to_string().as_bytes());
        h.update(b"\n");
    }
    Ok(h.finalize().to_hex().to_string())
}

fn prototype_for_category(
    cat: &mut Catalog,
    opts: &ClassifyOptions,
    category: &Category,
) -> Result<Vec<f32>> {
    let files = collect_example_files(category)?;
    let cache_key = prototype_cache_key(&files)?;
    if let Some(v) = cat.get_prototype(&opts.model, &cache_key)? {
        return Ok(v);
    }

    let mut vectors: Vec<Option<Vec<f32>>> = vec![None; files.len()];
    let mut missing_idx = Vec::new();
    let mut missing_paths = Vec::new();
    for (i, path) in files.iter().enumerate() {
        let canon = path.canonicalize().unwrap_or_else(|_| path.clone());
        let canon_str = canon.to_string_lossy().into_owned();
        let hash = match cat.file_hash(&canon_str)? {
            Some(h) => h,
            None => crate::scan::hash_file(&canon)
                .with_context(|| format!("hash example {}", canon.display()))?,
        };
        if let Some(v) = cat.get_embedding(&opts.model, &hash)? {
            vectors[i] = Some(v);
        } else {
            missing_idx.push(i);
            missing_paths.push(canon);
        }
    }
    if !missing_paths.is_empty() {
        let computed = crate::embed::embed_files(
            &opts.model,
            &opts.model_dir,
            &opts.frames_dir,
            &missing_paths,
        )?;
        for (slot, v) in missing_idx.into_iter().zip(computed) {
            vectors[slot] = Some(v);
        }
    }
    let mut centroid = vec![0.0f32; vectors[0].as_ref().map_or(0, Vec::len)];
    let mut count = 0usize;
    for v in vectors.into_iter().flatten() {
        if centroid.len() != v.len() {
            bail!(
                "category {:?}: inconsistent example embedding dims",
                category.name
            );
        }
        for (c, x) in centroid.iter_mut().zip(v.iter()) {
            *c += *x;
        }
        count += 1;
    }
    if count == 0 || centroid.is_empty() {
        bail!("category {:?}: no example embeddings", category.name);
    }
    for c in &mut centroid {
        *c /= count as f32;
    }
    let centroid = normalize(&centroid);
    cat.put_prototype(&opts.model, &cache_key, &centroid)?;
    Ok(centroid)
}

fn softmax(logits: &[f64], sigmoid: bool) -> Vec<f64> {
    if sigmoid {
        return logits.iter().map(|&x| 1.0 / (1.0 + (-x).exp())).collect();
    }
    let max = logits.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let exps: Vec<f64> = logits.iter().map(|&x| (x - max).exp()).collect();
    let sum: f64 = exps.iter().sum();
    if sum > 0.0 {
        exps.into_iter().map(|v| v / sum).collect()
    } else {
        vec![0.0; logits.len()]
    }
}

fn decide(probs: &[f64], cats: &[PreparedCategory]) -> (usize, f64, f64) {
    let mut top = 0usize;
    for i in 1..probs.len() {
        if probs[i] > probs[top] {
            top = i;
        }
    }
    let second = probs
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != top)
        .map(|(_, &p)| p)
        .fold(0.0f64, f64::max);
    let top_p = probs[top];
    let margin = top_p - second;
    let accepted = top_p >= cats[top].cat.threshold as f64 && margin >= cats[top].cat.margin as f64;
    if accepted {
        (top, top_p, margin)
    } else {
        (usize::MAX, top_p, margin)
    }
}

fn score_vectors(
    vectors_opt: Option<&Vec<Vec<f32>>>,
    mean: &[f32],
    cats: &[PreparedCategory],
) -> Vec<f64> {
    cats.iter()
        .map(|pc| {
            let sim = |p: &[f32]| -> f32 {
                match vectors_opt {
                    Some(frames) if !frames.is_empty() => frames
                        .iter()
                        .map(|v| dot(v, p))
                        .fold(f32::NEG_INFINITY, f32::max),
                    _ => dot(mean, p),
                }
            };
            let prompt = if pc.prompt_vecs.is_empty() {
                None
            } else {
                Some(
                    pc.prompt_vecs
                        .iter()
                        .map(|p| sim(p))
                        .fold(f32::NEG_INFINITY, f32::max),
                )
            };
            let proto = pc.proto.as_ref().map(|p| sim(p));
            let score = match (prompt, proto) {
                (Some(p), Some(e)) => {
                    let w = pc.cat.prompt_weight as f64;
                    p as f64 * w + e as f64 * (1.0 - w)
                }
                (Some(p), None) => p as f64,
                (None, Some(e)) => e as f64,
                (None, None) => f64::NEG_INFINITY,
            };
            score as f32
        })
        .map(|s| s as f64)
        .collect()
}

pub fn classify(
    cat: &mut Catalog,
    opts: &ClassifyOptions,
    progress: &Progress,
) -> Result<ClassifyReport> {
    let start = Instant::now();
    let tax = taxonomy::load(&opts.taxonomy)?;
    let dir = ensure_model(&opts.model_dir, &opts.model)?;
    let scales_path = dir.join("model_config.json");
    let scales_text = fs::read_to_string(&scales_path)
        .with_context(|| format!("read {}", scales_path.display()))?;
    let scales: ModelScales =
        serde_json::from_str(&scales_text).context("parse model_config.json")?;
    let sigmoid = scales
        .activation_function
        .as_deref()
        .is_some_and(|s| s.eq_ignore_ascii_case("sigmoid"));

    // prompt text cache: embed only uncached strings
    let mut prompt_text: BTreeMap<String, String> = BTreeMap::new();
    for c in &tax.categories {
        for p in &c.prompts {
            prompt_text.entry(text_hash(p)).or_insert_with(|| p.clone());
        }
    }
    let mut text_vecs = cat.load_text_embeddings(&opts.model)?;
    let missing: Vec<(String, String)> = prompt_text
        .iter()
        .filter(|(h, _)| !text_vecs.contains_key(*h))
        .map(|(h, t)| (h.clone(), t.clone()))
        .collect();
    if !missing.is_empty() {
        progress.set_phase("prompts", missing.len() as u64, "prompts");
        let embedder = TextEmbedder::from_local_dir(&dir)
            .build()
            .map_err(|e| anyhow!("load text model {}: {e}", dir.display()))?;
        let mut updates: Vec<(String, Vec<f32>)> = Vec::new();
        for chunk in missing.chunks(16) {
            let texts: Vec<&str> = chunk.iter().map(|(_, t)| t.as_str()).collect();
            let arr = embedder
                .embed_texts(&texts)
                .map_err(|e| anyhow!("embed prompts: {e}"))?;
            for (i, (h, _)) in chunk.iter().enumerate() {
                let row = arr.row(i);
                let v = normalize(&row.iter().copied().collect::<Vec<f32>>());
                updates.push((h.clone(), v));
            }
            progress.inc(chunk.len() as u64);
        }
        for (h, v) in &updates {
            text_vecs.insert(h.clone(), v.clone());
        }
        cat.put_text_embeddings(&opts.model, &updates)?;
    }

    let proto_total = tax
        .categories
        .iter()
        .filter(|c| !c.examples.is_empty())
        .count() as u64;
    if proto_total > 0 {
        progress.set_phase("prototypes", proto_total, "categories");
    }
    let mut prepared: Vec<PreparedCategory> = Vec::with_capacity(tax.categories.len());
    for c in &tax.categories {
        let prompt_vecs: Vec<Vec<f32>> = c
            .prompts
            .iter()
            .filter_map(|p| text_vecs.get(&text_hash(p)).cloned())
            .map(|v| normalize(&v))
            .collect();
        let proto = if c.examples.is_empty() {
            None
        } else {
            let p = prototype_for_category(cat, opts, c)?;
            progress.inc(1);
            Some(p)
        };
        let mode = match (!prompt_vecs.is_empty(), proto.is_some()) {
            (true, true) => "blended",
            (true, false) => "prompts",
            (false, true) => "examples",
            _ => bail!("category {:?} has no usable prompts or examples", c.name),
        };
        prepared.push(PreparedCategory {
            cat: c.clone(),
            prompt_vecs,
            proto,
            mode: mode.into(),
        });
    }

    let embeddings_all = cat.load_embeddings(&opts.model)?;
    let total_embedded = embeddings_all.len();
    let embeddings: HashMap<String, Vec<f32>> = embeddings_all.into_iter().collect();
    let frames = cat.load_frame_embeddings(&opts.model)?;
    let already_classified = cat.classification_count(&tax.hash, &opts.model)?;
    let pending = cat.pending_classifications(&tax.hash, &opts.model)?;
    progress.set_phase("classify", pending.len() as u64, "media");

    let mut errors = Vec::new();
    for chunk in pending.chunks(256) {
        let mut batch: Vec<crate::catalog::ClassificationRow> = Vec::with_capacity(chunk.len());
        for hash in chunk {
            let Some(mean) = embeddings.get(hash) else {
                errors.push(ClassifyError {
                    path: hash.clone(),
                    stage: "embedding".into(),
                    error: "missing mean embedding".into(),
                });
                continue;
            };
            let frame_vecs = frames.get(hash);
            let scores = score_vectors(frame_vecs, mean, &prepared);
            let logits: Vec<f64> = scores
                .iter()
                .map(|&s| s * scales.logit_scale as f64 + scales.logit_bias as f64)
                .collect();
            let probs = softmax(&logits, sigmoid);
            let (idx, top_p, margin) = decide(&probs, &prepared);
            let (category, source) = if idx == usize::MAX {
                ("unknown".to_string(), "threshold".to_string())
            } else {
                (prepared[idx].cat.name.clone(), prepared[idx].mode.clone())
            };
            batch.push((hash.clone(), category, top_p as f32, margin as f32, source));
        }
        cat.put_classifications(&tax.hash, &opts.model, &batch)?;
        progress.inc(chunk.len() as u64);
    }

    let db = cat.load_classifications(&tax.hash, &opts.model)?;
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut items = Vec::with_capacity(db.len());
    for (hash, category, score, margin, source) in db {
        *counts.entry(category.clone()).or_default() += 1;
        items.push(ClassifiedItem {
            hash,
            category,
            score,
            margin,
            source,
        });
    }
    let unknown = counts.get("unknown").copied().unwrap_or(0);
    let mut report = ClassifyReport {
        taxonomy: opts.taxonomy.to_string_lossy().into_owned(),
        taxonomy_hash: tax.hash.clone(),
        model: opts.model.clone(),
        total_embedded,
        already_classified,
        pending: pending.len(),
        classified: pending.len(),
        unknown,
        counts,
        items,
        errors,
        elapsed_ms: 0,
    };
    report.elapsed_ms = start.elapsed().as_millis();
    let manifest = opts.out.join("manifests").join("classify.json");
    if let Some(parent) = manifest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(
        &manifest,
        format!("{}\n", serde_json::to_string_pretty(&report)?),
    )?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taxonomy::Category;
    use std::time::SystemTime;

    fn cat(name: &str, threshold: f32, margin: f32) -> PreparedCategory {
        PreparedCategory {
            cat: Category {
                name: name.into(),
                output: name.into(),
                prompts: vec!["x".into()],
                examples: vec![],
                threshold,
                margin,
                prompt_weight: 0.5,
            },
            prompt_vecs: vec![],
            proto: None,
            mode: "prompts".into(),
        }
    }

    #[test]
    fn decide_applies_threshold_and_margin() {
        let cats = [cat("a", 0.25, 0.05), cat("b", 0.25, 0.05)];
        assert_eq!(decide(&[0.5, 0.5], &cats).0, usize::MAX); // tie: margin 0 fails
        let (idx, top, margin) = decide(&[0.5, 0.2], &cats);
        assert_eq!(idx, 0);
        assert!((top - 0.5).abs() < 1e-6);
        assert!((margin - 0.3).abs() < 1e-6);
        let (idx2, _, m2) = decide(&[0.28, 0.26], &cats);
        assert_eq!(idx2, usize::MAX);
        assert!((m2 - 0.02).abs() < 1e-6);
        let (idx3, _, _) = decide(&[0.15, 0.05], &cats);
        assert_eq!(idx3, usize::MAX);
    }

    #[test]
    fn softmax_sums_and_sigmoid_bounds() {
        let p = softmax(&[1.0, 2.0, 3.0], false);
        assert!((p.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert!(p[2] > p[1] && p[1] > p[0]);
        let s = softmax(&[-10.0, 0.0, 10.0], true);
        assert!(s[0] < 0.001 && s[2] > 0.999);
    }

    #[test]
    fn end_to_end_with_cached_prompt_vectors() {
        let dir = std::env::temp_dir().join(format!(
            "sift-classify-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let out = dir.join("out");
        fs::create_dir_all(&out).unwrap();
        let model_base = out.join(".sift").join("models");
        let model_id = "test/model";
        let model_dir = model_base.join(model_id);
        fs::create_dir_all(&model_dir).unwrap();
        for f in open_clip_inference::model_manager::MODEL_FILES {
            fs::write(model_dir.join(f), b"x").unwrap();
        }
        fs::write(
            model_dir.join("model_config.json"),
            r#"{"logit_scale":2.0,"logit_bias":0.0,"activation_function":"softmax"}"#,
        )
        .unwrap();

        let mut catalog = Catalog::open(&out.join("catalog.sqlite")).unwrap();
        catalog
            .put_embeddings(
                model_id,
                &[
                    ("h1".into(), vec![1.0, 0.0]),
                    ("h2".into(), vec![0.0, 1.0]),
                    ("h3".into(), vec![0.0, 1.0]),
                ],
            )
            .unwrap();
        catalog
            .put_frame_embeddings(model_id, "h3", &[(0, 1000, vec![1.0, 0.0])])
            .unwrap();
        catalog
            .put_text_embeddings(
                model_id,
                &[
                    (text_hash("a cat"), vec![1.0, 0.0]),
                    (text_hash("a dog"), vec![0.0, 1.0]),
                ],
            )
            .unwrap();

        let tax_path = dir.join("taxonomy.toml");
        fs::write(
            &tax_path,
            "version = 1\n[[categories]]\nname='cat'\nprompts=['a cat']\nthreshold=0.4\nmargin=0.1\n[[categories]]\nname='dog'\nprompts=['a dog']\nthreshold=0.4\nmargin=0.1\n",
        )
        .unwrap();
        let opts = ClassifyOptions {
            taxonomy: tax_path,
            model: model_id.into(),
            model_dir: model_base,
            frames_dir: out.join(".sift").join("frames"),
            out: out.clone(),
        };
        let pg = Progress::noop();
        let r = classify(&mut catalog, &opts, &pg).unwrap();
        assert_eq!(r.pending, 3);
        assert_eq!(r.classified, 3);
        assert_eq!(r.counts.get("cat"), Some(&2));
        assert_eq!(r.counts.get("dog"), Some(&1));
        let c1 = r.items.iter().find(|i| i.hash == "h1").unwrap();
        assert_eq!(c1.category, "cat");
        assert_eq!(c1.source, "prompts");
        // h3 mean looks like dog, but its keyframe looks like cat -> max frame wins
        let c3 = r.items.iter().find(|i| i.hash == "h3").unwrap();
        assert_eq!(c3.category, "cat");
        assert!(out.join("manifests").join("classify.json").exists());

        let r2 = classify(&mut catalog, &opts, &pg).unwrap();
        assert_eq!(r2.pending, 0);
        assert_eq!(r2.classified, 0);
        assert_eq!(r2.already_classified, 3);
        assert_eq!(r2.items.len(), 3);
        let _ = fs::remove_dir_all(&dir);
    }
}
