//! Surface-cache semantic indexing and read-only virtual views.
//! This module never downloads a model and never changes library state or media.

use anyhow::{Context, Result, anyhow, bail};
use open_clip_inference::{TextEmbedder, VisionEmbedder};
use rayon::prelude::*;
use rusqlite::{Connection, params};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use usearch::{Index, IndexOptions as HnswOptions, MetricKind, ScalarKind};
use walkdir::WalkDir;

use crate::library::Library;
use crate::model_manifest::{self, Validation};
use crate::paths::{RelPath, is_protected, relative_to};
use crate::progress::CancelToken;

pub const DEFAULT_K: usize = 10;
pub const DEFAULT_THRESHOLD: f32 = 0.80;

pub struct SemanticStore {
    conn: Connection,
}

#[derive(Debug, Clone)]
pub struct StoredVector {
    pub hash: String,
    pub vector: Vec<half::f16>,
}

fn cache_path(cache_dir: &Path, library_id: &str) -> PathBuf {
    cache_dir.join(library_id).join("semantic.sqlite")
}

impl SemanticStore {
    pub fn open(cache_dir: &Path, library_id: &str) -> Result<Self> {
        let path = cache_path(cache_dir, library_id);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode=DELETE;
             PRAGMA synchronous=FULL;
             CREATE TABLE IF NOT EXISTS semantic_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS embeddings (
                 model_id TEXT NOT NULL,
                 model_revision TEXT NOT NULL,
                 recipe_id TEXT NOT NULL,
                 content_hash TEXT NOT NULL,
                 dimensions INTEGER NOT NULL,
                 vector BLOB NOT NULL,
                 PRIMARY KEY (model_id, model_revision, recipe_id, content_hash)
             );",
        )?;
        conn.execute(
            "INSERT OR REPLACE INTO semantic_meta(key, value) VALUES ('library_id', ?1)",
            params![library_id],
        )?;
        Ok(Self { conn })
    }

    fn has_embedding(
        &self,
        model_id: &str,
        revision: &str,
        recipe_id: &str,
        hash: &str,
    ) -> Result<bool> {
        let count: i64 = self.conn.query_row(
            "SELECT count(*) FROM embeddings WHERE model_id=?1 AND model_revision=?2 AND recipe_id=?3 AND content_hash=?4",
            params![model_id, revision, recipe_id, hash],
            |r| r.get(0),
        )?;
        Ok(count > 0)
    }

    fn put(
        &self,
        model_id: &str,
        revision: &str,
        recipe_id: &str,
        hash: &str,
        vector: &[f32],
    ) -> Result<()> {
        let mut blob = Vec::with_capacity(vector.len() * 2);
        for value in vector {
            blob.extend_from_slice(&half::f16::from_f32(*value).to_le_bytes());
        }
        self.conn.execute(
            "INSERT OR REPLACE INTO embeddings(model_id, model_revision, recipe_id, content_hash, dimensions, vector)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![model_id, revision, recipe_id, hash, vector.len() as i64, blob],
        )?;
        Ok(())
    }

    pub fn load(
        &self,
        model_id: &str,
        revision: &str,
        recipe_id: &str,
    ) -> Result<Vec<StoredVector>> {
        let mut stmt = self.conn.prepare(
            "SELECT content_hash, dimensions, vector FROM embeddings
             WHERE model_id=?1 AND model_revision=?2 AND recipe_id=?3 ORDER BY content_hash",
        )?;
        let rows = stmt.query_map(params![model_id, revision, recipe_id], |r| {
            let hash: String = r.get(0)?;
            let dim: i64 = r.get(1)?;
            let blob: Vec<u8> = r.get(2)?;
            Ok((hash, dim as usize, blob))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (hash, dim, blob) = row?;
            if blob.len() != dim * 2 {
                bail!("corrupt semantic cache vector for {hash}");
            }
            let vector = blob
                .chunks_exact(2)
                .map(|c| half::f16::from_le_bytes([c[0], c[1]]))
                .collect();
            out.push(StoredVector { hash, vector });
        }
        Ok(out)
    }
}

#[derive(Debug, Serialize)]
pub struct SemanticError {
    pub path: String,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct IndexReport {
    pub model_id: String,
    pub model_revision: String,
    pub recipe_id: String,
    pub total_images: usize,
    pub already_indexed: usize,
    pub attempted: usize,
    pub indexed: usize,
    pub failed: usize,
    pub batches: usize,
    pub stopped: bool,
    pub errors: Vec<SemanticError>,
}

pub struct IndexOptions<'a> {
    pub model_id: Option<&'a str>,
    pub model_dir: &'a Path,
    pub cache_dir: &'a Path,
    pub recipe_id: &'a str,
    pub batch_size: usize,
    pub cancel: &'a CancelToken,
}

fn model_loaded(model_dir: &Path, explicit: Option<&str>) -> Result<(Validation, VisionEmbedder)> {
    let validation = model_manifest::validate_model_dir(model_dir, explicit, true)?;
    let embedder = VisionEmbedder::from_local_dir(model_dir)
        .with_memory_pattern(false)
        .build()
        .map_err(|e| anyhow!("load vision model: {e}"))?;
    Ok((validation, embedder))
}

fn normalized_row(row: &[f32]) -> Vec<f32> {
    let norm = row.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        row.iter().map(|x| x / norm).collect()
    } else {
        row.to_vec()
    }
}

fn media_paths(library: &Library) -> Result<Vec<(RelPath, PathBuf)>> {
    let mut out = Vec::new();
    for entry in WalkDir::new(library.root())
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            relative_to(library.root(), e.path())
                .map(|r| !is_protected(&r))
                .unwrap_or(false)
        })
    {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = relative_to(library.root(), entry.path())?;
        if crate::media::classify_path(entry.path()).is_some() {
            out.push((rel, entry.path().to_path_buf()));
        }
    }
    out.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
    Ok(out)
}

/// Embed missing images into the surface cache. Video and platform decode
/// adapters are supplied by the Android layer; this path indexes images.
pub fn index_images(library: &Library, opts: &IndexOptions<'_>) -> Result<IndexReport> {
    if opts.batch_size == 0 {
        bail!("batch size must be > 0");
    }
    let validation = model_manifest::validate_model_dir(opts.model_dir, opts.model_id, true)?;
    let store = SemanticStore::open(opts.cache_dir, &library.meta().library_id)?;
    let images: Vec<(RelPath, PathBuf)> = media_paths(library)?
        .into_iter()
        .filter(|(_, p)| crate::media::classify_path(p).is_some_and(|(_, k)| k.as_str() == "image"))
        .collect();
    let mut pending = Vec::new();
    let mut already = 0usize;
    for (rel, path) in &images {
        let hash = format!("blake3:{}", crate::scan::hash_file(path)?);
        if store.has_embedding(
            &validation.model_id,
            &validation.revision,
            opts.recipe_id,
            &hash,
        )? {
            already += 1;
        } else {
            pending.push((rel.clone(), path.clone(), hash));
        }
    }
    let mut report = IndexReport {
        model_id: validation.model_id.clone(),
        model_revision: validation.revision.clone(),
        recipe_id: opts.recipe_id.to_string(),
        total_images: images.len(),
        already_indexed: already,
        attempted: 0,
        indexed: 0,
        failed: 0,
        batches: 0,
        stopped: false,
        errors: Vec::new(),
    };
    if pending.is_empty() {
        return Ok(report);
    }
    let (_, embedder) = model_loaded(opts.model_dir, Some(&validation.model_id))?;
    let mut pos = 0usize;
    while pos < pending.len() {
        if opts.cancel.is_cancelled() {
            report.stopped = true;
            break;
        }
        let end = (pos + opts.batch_size).min(pending.len());
        let chunk = &pending[pos..end];
        let decoded: Vec<Result<(String, image::DynamicImage)>> = chunk
            .par_iter()
            .map(|(_, path, hash)| {
                let img = crate::signature::load_image(path)
                    .with_context(|| format!("decode {}", path.display()))?;
                let img = if img.width() > 1024 || img.height() > 1024 {
                    img.resize(1024, 1024, image::imageops::FilterType::Triangle)
                } else {
                    img
                };
                Ok((hash.clone(), img))
            })
            .collect();
        let mut good = Vec::new();
        for (item, result) in chunk.iter().zip(decoded) {
            report.attempted += 1;
            match result {
                Ok((hash, img)) => good.push((item.0.clone(), item.1.clone(), hash, img)),
                Err(err) => {
                    report.failed += 1;
                    report.errors.push(SemanticError {
                        path: item.0.as_str().to_string(),
                        message: format!("{err:#}"),
                    });
                }
            }
        }
        if !good.is_empty() {
            let imgs: Vec<image::DynamicImage> = good.iter().map(|g| g.3.clone()).collect();
            match embedder.embed_images(&imgs) {
                Ok(vectors) => {
                    for (row, (_, _, hash, _)) in good.iter().enumerate() {
                        let raw: Vec<f32> = vectors.row(row).iter().copied().collect();
                        store.put(
                            &validation.model_id,
                            &validation.revision,
                            opts.recipe_id,
                            hash,
                            &normalized_row(&raw),
                        )?;
                        report.indexed += 1;
                    }
                }
                Err(err) => {
                    report.failed += good.len();
                    for (rel, _, _, _) in &good {
                        report.errors.push(SemanticError {
                            path: rel.as_str().to_string(),
                            message: format!("inference failed: {err}"),
                        });
                    }
                }
            }
        }
        report.batches += 1;
        pos = end;
    }
    Ok(report)
}

#[derive(Debug, Clone, Serialize)]
pub struct VirtualMember {
    pub path: String,
    pub hash: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct VirtualGroup {
    pub id: String,
    pub label: String,
    pub members: Vec<VirtualMember>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VirtualTag {
    pub id: String,
    pub label: String,
    pub taxonomy_hash: String,
    pub members: Vec<VirtualMember>,
}

fn current_paths(library: &Library) -> Result<HashMap<String, Vec<RelPath>>> {
    let mut map: HashMap<String, Vec<RelPath>> = HashMap::new();
    for (rel, path) in media_paths(library)? {
        let hash = format!("blake3:{}", crate::scan::hash_file(&path)?);
        map.entry(hash).or_default().push(rel);
    }
    Ok(map)
}

fn normalize(v: &[f32]) -> Vec<f32> {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        v.iter().map(|x| x / norm).collect()
    } else {
        v.to_vec()
    }
}

fn dot(a: &[half::f16], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x.to_f32() * y).sum()
}

fn cluster_id(hashes: &[&str]) -> String {
    let mut sorted = hashes.to_vec();
    sorted.sort_unstable();
    let mut h = blake3::Hasher::new();
    for hash in sorted {
        h.update(hash.as_bytes());
        h.update(b"\n");
    }
    format!("cluster-{}", &h.finalize().to_hex()[..12])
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

fn softmax(logits: &[f64], sigmoid: bool) -> Vec<f64> {
    if sigmoid {
        return logits.iter().map(|&x| 1.0 / (1.0 + (-x).exp())).collect();
    }
    let max = logits.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let exps: Vec<f64> = logits.iter().map(|&x| (x - max).exp()).collect();
    let sum: f64 = exps.iter().sum::<f64>();
    if sum > 0.0 {
        exps.into_iter().map(|v| v / sum).collect()
    } else {
        vec![0.0; logits.len()]
    }
}

fn components(items: &[StoredVector], k: usize, threshold: f32) -> Result<Vec<Vec<usize>>> {
    let n = items.len();
    if n == 0 {
        return Ok(Vec::new());
    }
    let dim = items[0].vector.len();
    let opts = HnswOptions {
        dimensions: dim,
        metric: MetricKind::Cos,
        quantization: ScalarKind::F16,
        connectivity: 16,
        expansion_add: 0,
        expansion_search: 0,
        multi: false,
    };
    let index = Index::new(&opts).map_err(|e| anyhow!("create hnsw index: {e}"))?;
    index
        .reserve(n)
        .map_err(|e| anyhow!("reserve hnsw index: {e}"))?;
    let mut buf = vec![0f32; dim];
    for (i, item) in items.iter().enumerate() {
        for (dst, src) in buf.iter_mut().zip(&item.vector) {
            *dst = src.to_f32();
        }
        index
            .add(i as u64, &buf)
            .map_err(|e| anyhow!("hnsw add {i}: {e}"))?;
    }
    let mut knn: Vec<HashSet<usize>> = vec![HashSet::new(); n];
    for (i, item) in items.iter().enumerate() {
        for (dst, src) in buf.iter_mut().zip(&item.vector) {
            *dst = src.to_f32();
        }
        let matches = index
            .search(&buf, (k + 1).min(n))
            .map_err(|e| anyhow!("hnsw search {i}: {e}"))?;
        let mut added = 0;
        for key in matches.keys {
            let j = key as usize;
            if j == i || j >= n {
                continue;
            }
            if dot(
                &items[j].vector,
                &item.vector.iter().map(|x| x.to_f32()).collect::<Vec<_>>(),
            ) >= threshold
            {
                knn[i].insert(j);
                added += 1;
                if added >= k {
                    break;
                }
            }
        }
    }
    let mut mutual = vec![Vec::new(); n];
    for i in 0..n {
        for &j in &knn[i] {
            if i < j && knn[j].contains(&i) {
                mutual[i].push(j);
                mutual[j].push(i);
            }
        }
    }
    let mut visited = vec![false; n];
    let mut groups = Vec::new();
    for seed in 0..n {
        if visited[seed] {
            continue;
        }
        visited[seed] = true;
        let mut members = vec![seed];
        let mut queue = std::collections::VecDeque::from([seed]);
        let seed_f32: Vec<f32> = items[seed].vector.iter().map(|x| x.to_f32()).collect();
        let mut sum = seed_f32.clone();
        while let Some(u) = queue.pop_front() {
            for &j in &mutual[u] {
                if visited[j] {
                    continue;
                }
                let candidate: Vec<f32> = items[j].vector.iter().map(|x| x.to_f32()).collect();
                let cent = normalize(&sum);
                if dot(&items[j].vector, &seed_f32) < threshold
                    || dot(&items[j].vector, &cent) < threshold
                {
                    continue;
                }
                visited[j] = true;
                members.push(j);
                for (s, x) in sum.iter_mut().zip(candidate) {
                    *s += x;
                }
                queue.push_back(j);
            }
        }
        members.sort_unstable();
        groups.push(members);
    }
    Ok(groups)
}

pub fn list_groups(
    library: &Library,
    cache_dir: &Path,
    model_id: Option<&str>,
    recipe_id: &str,
    k: usize,
    threshold: f32,
) -> Result<Vec<VirtualGroup>> {
    let model_id = model_manifest::resolve_model_id(model_id)?;
    let manifest = model_manifest::manifest_for(model_id)?;
    let store = SemanticStore::open(cache_dir, &library.meta().library_id)?;
    let vectors = store.load(model_id, manifest.revision, recipe_id)?;
    let paths = current_paths(library)?;
    let mut out = Vec::new();
    for members in components(&vectors, k.max(1), threshold)? {
        if members.len() < 2 {
            continue;
        }
        let hashes: Vec<String> = members.iter().map(|&i| vectors[i].hash.clone()).collect();
        let refs: Vec<&str> = hashes.iter().map(String::as_str).collect();
        let id = cluster_id(&refs);
        let mut virtual_members = Vec::new();
        for hash in &hashes {
            if let Some(list) = paths.get(hash) {
                for rel in list {
                    virtual_members.push(VirtualMember {
                        path: rel.as_str().to_string(),
                        hash: hash.clone(),
                    });
                }
            }
        }
        if virtual_members.is_empty() {
            continue;
        }
        out.push(VirtualGroup {
            id: id.clone(),
            label: id,
            members: virtual_members,
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// Prompt-only taxonomy view for the first experimental slice. Taxonomies
/// with example prototypes are rejected rather than silently misclassified.
pub fn list_tags(
    library: &Library,
    cache_dir: &Path,
    model_id: Option<&str>,
    model_dir: &Path,
    recipe_id: &str,
    taxonomy_path: &Path,
) -> Result<Vec<VirtualTag>> {
    let model_id = model_manifest::resolve_model_id(model_id)?;
    let manifest = model_manifest::manifest_for(model_id)?;
    model_manifest::validate_model_dir(model_dir, Some(model_id), true)?;
    let taxonomy = crate::taxonomy::load(taxonomy_path)?;
    for category in &taxonomy.categories {
        if !category.examples.is_empty() {
            bail!(
                "taxonomy example prototypes are not supported in this slice: {}",
                category.name
            );
        }
        if category.prompts.is_empty() {
            bail!("taxonomy category has no prompts: {}", category.name);
        }
    }
    let store = SemanticStore::open(cache_dir, &library.meta().library_id)?;
    let vectors = store.load(model_id, manifest.revision, recipe_id)?;
    let paths = current_paths(library)?;
    let text = TextEmbedder::from_local_dir(model_dir)
        .build()
        .map_err(|e| anyhow!("load text model: {e}"))?;
    let mut scores: Vec<(String, Vec<f32>)> = Vec::new();
    for category in &taxonomy.categories {
        let prompts: Vec<String> = category.prompts.clone();
        let refs: Vec<&str> = prompts.iter().map(String::as_str).collect();
        let arr = text
            .embed_texts(&refs)
            .map_err(|e| anyhow!("embed prompts: {e}"))?;
        let category_vecs: Vec<Vec<f32>> = (0..prompts.len())
            .map(|row| normalize(&arr.row(row).iter().copied().collect::<Vec<_>>()))
            .collect();
        scores.push((
            category.name.clone(),
            category_vecs.into_iter().flatten().collect(),
        ));
    }
    let models_config = fs::read_to_string(model_dir.join("model_config.json"))?;
    let scales: ModelScales = serde_json::from_str(&models_config)?;
    let sigmoid = scales.activation_function.as_deref() == Some("sigmoid");
    let mut tags: BTreeMap<String, Vec<VirtualMember>> = BTreeMap::new();
    let dims: Vec<usize> = taxonomy
        .categories
        .iter()
        .map(|c| c.prompts.len())
        .collect();
    for item in &vectors {
        let mut best_scores = Vec::with_capacity(taxonomy.categories.len());
        let mut offset = 0;
        for (ci, category) in taxonomy.categories.iter().enumerate() {
            let count = dims[ci];
            let mut best = f32::NEG_INFINITY;
            for p in 0..count {
                let start = offset + p * item.vector.len();
                let end = start + item.vector.len();
                let vec = &scores[ci].1[start..end];
                best = best.max(dot(&item.vector, vec));
            }
            offset += count * item.vector.len();
            best_scores.push((best, category));
        }
        let logits: Vec<f64> = best_scores
            .iter()
            .map(|(score, _)| *score as f64 * scales.logit_scale as f64 + scales.logit_bias as f64)
            .collect();
        let probs = softmax(&logits, sigmoid);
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
            .map(|(_, p)| *p)
            .fold(0.0f64, f64::max);
        let top_p = probs[top];
        let margin = top_p - second;
        let category = best_scores[top].1;
        if top_p >= category.threshold as f64 && margin >= category.margin as f64 {
            if let Some(list) = paths.get(&item.hash) {
                let entry = tags.entry(category.name.clone()).or_default();
                for rel in list {
                    entry.push(VirtualMember {
                        path: rel.as_str().to_string(),
                        hash: item.hash.clone(),
                    });
                }
            }
        }
    }
    Ok(tags
        .into_iter()
        .map(|(label, members)| VirtualTag {
            id: format!("tag-{}", label),
            label,
            taxonomy_hash: taxonomy.hash.clone(),
            members,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vec(values: &[f32]) -> StoredVector {
        StoredVector {
            hash: format!("blake3:{:?}", values),
            vector: values.iter().map(|v| half::f16::from_f32(*v)).collect(),
        }
    }

    #[test]
    fn cache_separates_model_revision_and_recipe() {
        let dir = std::env::temp_dir().join(format!(
            "sift-semantic-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = SemanticStore::open(&dir, "lib-1").unwrap();
        store
            .put("s2", "rev1", "rust-image-v1", "blake3:a", &[1.0, 0.0])
            .unwrap();
        assert_eq!(store.load("s2", "rev1", "rust-image-v1").unwrap().len(), 1);
        assert_eq!(store.load("s2", "rev2", "rust-image-v1").unwrap().len(), 0);
        assert_eq!(
            store.load("s2", "rev1", "android-image-v1").unwrap().len(),
            0
        );
        assert_eq!(store.load("s0", "rev1", "rust-image-v1").unwrap().len(), 0);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn groups_keep_only_mutual_similar_pairs_and_have_stable_ids() {
        let items = vec![vec(&[1.0, 0.0]), vec(&[0.99, 0.01]), vec(&[0.0, 1.0])];
        let groups = components(&items, 2, 0.9).unwrap();
        let sized: Vec<_> = groups.into_iter().filter(|g| g.len() > 1).collect();
        assert_eq!(sized.len(), 1);
        assert_eq!(sized[0], vec![0, 1]);
        let hashes = [items[0].hash.as_str(), items[1].hash.as_str()];
        let mut reversed = [hashes[1], hashes[0]];
        let first = cluster_id(&hashes);
        assert_eq!(first, cluster_id(&reversed));
        reversed.swap(0, 1);
        assert_eq!(first, cluster_id(&reversed));
        assert_ne!(
            first,
            cluster_id(&[items[0].hash.as_str(), items[2].hash.as_str()])
        );
    }
}
