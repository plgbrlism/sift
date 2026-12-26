use anyhow::{Result, anyhow};
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;
use usearch::{Index, IndexOptions, MetricKind, ScalarKind};

use crate::apply::{journal_finish, journal_start_with_op_id, locate, new_op_id, place};
use crate::catalog::Catalog;
use crate::error::{ErrorCode, ErrorRecord, error_code};
use crate::progress::Progress;

pub type ClusterError = ErrorRecord;

#[derive(Debug, Serialize)]
pub struct ClusterMember {
    pub hash: String,
    pub paths: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Cluster {
    pub id: String,
    pub size: usize,
    pub representative_hash: String,
    pub representative: String,
    pub mean_similarity: f32,
    pub members: Vec<ClusterMember>,
}

#[derive(Debug, Serialize)]
pub struct ClusterReport {
    pub model: String,
    pub vectors: usize,
    pub k: usize,
    pub threshold: f32,
    pub clusters: Vec<Cluster>,
    pub clustered_vectors: usize,
    pub singletons: usize,
    pub copied: usize,
    pub hardlinked: usize,
    pub skipped: usize,
    pub index_path: String,
    pub elapsed_ms: u128,
    pub errors: Vec<ClusterError>,
}

pub struct ClusterOptions {
    pub model: String,
    pub k: usize,
    pub threshold: f32,
    pub out: PathBuf,
    pub state: PathBuf,
    pub cache_dir: PathBuf,
}

type F16Vec = Vec<half::f16>;

fn dot_f16(a: &[half::f16], b: &[half::f16]) -> f32 {
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| x.to_f32() * y.to_f32())
        .sum()
}

fn dot_f16_f32(a: &[half::f16], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x.to_f32() * y).sum()
}

fn to_f32(v: &[half::f16]) -> Vec<f32> {
    v.iter().map(|x| x.to_f32()).collect()
}

fn find_components(
    items: &[(String, F16Vec)],
    k: usize,
    threshold: f32,
    index_path: Option<&Path>,
    progress: &Progress,
) -> Result<Vec<Vec<usize>>> {
    let n = items.len();
    if n == 0 {
        return Ok(Vec::new());
    }
    let dim = items[0].1.len();
    if dim == 0 || items.iter().any(|(_, v)| v.len() != dim) {
        anyhow::bail!("embedding dimensions are inconsistent");
    }
    let opts = IndexOptions {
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
    progress.set_phase("index", n as u64, "vectors");
    let mut fbuf: Vec<f32> = vec![0.0; dim];
    for (i, (_, vec)) in items.iter().enumerate() {
        for (dst, src) in fbuf.iter_mut().zip(vec.iter()) {
            *dst = src.to_f32();
        }
        index
            .add(i as u64, fbuf.as_slice())
            .map_err(|e| anyhow!("hnsw add {i}: {e}"))?;
        progress.inc(1);
    }
    if let Some(path) = index_path {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let p = path.to_string_lossy();
        index
            .save(&p)
            .map_err(|e| anyhow!("save hnsw index {}: {e}", path.display()))?;
    }

    let mut knn: Vec<HashSet<usize>> = vec![HashSet::new(); n];
    progress.set_phase("search", n as u64, "vectors");
    for (i, (_, vec)) in items.iter().enumerate() {
        for (dst, src) in fbuf.iter_mut().zip(vec.iter()) {
            *dst = src.to_f32();
        }
        let matches = index
            .search(fbuf.as_slice(), (k + 1).min(n))
            .map_err(|e| anyhow!("hnsw search {i}: {e}"))?;
        let mut added = 0usize;
        for key in matches.keys {
            let j = key as usize;
            if j == i || j >= n {
                continue;
            }
            if dot_f16(vec, &items[j].1) >= threshold {
                knn[i].insert(j);
                added += 1;
                if added >= k {
                    break;
                }
            }
        }
        progress.inc(1);
    }

    // mutual edges only, then greedy BFS with centroid check so chains
    // of one-directional or drifting neighbors cannot form giant clusters
    let mut mutual: Vec<Vec<usize>> = vec![Vec::new(); n];
    for i in 0..n {
        for &j in &knn[i] {
            if i < j && knn[j].contains(&i) {
                mutual[i].push(j);
                mutual[j].push(i);
            }
        }
    }
    for list in &mut mutual {
        list.sort_unstable();
    }

    let mut visited = vec![false; n];
    let mut out = Vec::new();
    for seed in 0..n {
        if visited[seed] {
            continue;
        }
        visited[seed] = true;
        let mut members = vec![seed];
        let mut sum = to_f32(&items[seed].1);
        let mut centroid = normalize(&sum);
        let mut queue = std::collections::VecDeque::from([seed]);
        while let Some(u) = queue.pop_front() {
            for &j in &mutual[u] {
                if visited[j] {
                    continue;
                }
                if dot_f16(&items[j].1, &items[seed].1) < threshold
                    || dot_f16_f32(&items[j].1, &centroid) < threshold
                {
                    continue;
                }
                if sum.len() != items[j].1.len() {
                    continue;
                }
                visited[j] = true;
                members.push(j);
                for (s, x) in sum.iter_mut().zip(items[j].1.iter()) {
                    *s += x.to_f32();
                }
                centroid = normalize(&sum);
                queue.push_back(j);
            }
        }
        members.sort_unstable();
        out.push(members);
    }
    out.sort_by_key(|g| g[0]);
    Ok(out)
}

fn normalize(v: &[f32]) -> Vec<f32> {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        v.iter().map(|x| x / norm).collect()
    } else {
        v.to_vec()
    }
}

fn cluster_id(hashes: &[&str]) -> String {
    let mut h = blake3::Hasher::new();
    for hash in hashes {
        h.update(hash.as_bytes());
        h.update(b"\n");
    }
    format!("cluster-{}", &h.finalize().to_hex()[..12])
}

pub fn cluster(
    cat: &mut Catalog,
    opts: &ClusterOptions,
    progress: &Progress,
) -> Result<ClusterReport> {
    progress.check_cancel()?;
    if opts.k == 0 {
        anyhow::bail!("--k must be > 0");
    }
    if !(opts.threshold.is_finite() && (-1.0..=1.0).contains(&opts.threshold)) {
        anyhow::bail!("--threshold must be between -1 and 1");
    }
    let start = Instant::now();
    let items = cat.load_embeddings_f16(&opts.model)?;
    if items.is_empty() {
        anyhow::bail!(
            "no embeddings for model {}; run `sift embed` first",
            opts.model
        );
    }
    let out = crate::fsutil::resolve_existing(&opts.out);
    let mut paths = cat.paths_by_hash()?;
    for ps in paths.values_mut() {
        ps.retain(|p| !Path::new(p).starts_with(&out));
    }
    let roots = cat.roots()?;
    let safe_model: String = opts
        .model
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let index_path = opts.cache_dir.join(format!("hnsw-{safe_model}.usearch"));
    let groups = find_components(&items, opts.k, opts.threshold, Some(&index_path), progress)?;
    let total_paths: u64 = groups
        .iter()
        .filter(|g| g.len() >= 2)
        .flat_map(|g| g.iter())
        .map(|&i| paths.get(&items[i].0).map_or(0, |p| p.len() as u64))
        .sum();
    progress.set_phase("copy", total_paths, "files");

    let mut report = ClusterReport {
        model: opts.model.clone(),
        vectors: items.len(),
        k: opts.k,
        threshold: opts.threshold,
        clusters: Vec::new(),
        clustered_vectors: 0,
        singletons: 0,
        copied: 0,
        hardlinked: 0,
        skipped: 0,
        index_path: index_path.to_string_lossy().into_owned(),
        elapsed_ms: 0,
        errors: Vec::new(),
    };

    let mut synced_dirs: HashSet<PathBuf> = HashSet::new();
    for mut members in groups {
        if members.len() < 2 {
            continue;
        }
        report.clustered_vectors += members.len();
        members.sort_by(|&a, &b| items[a].0.cmp(&items[b].0));
        let hashes: Vec<&str> = members.iter().map(|&i| items[i].0.as_str()).collect();
        let id = cluster_id(&hashes);

        let mut pair_sum = 0.0f64;
        let mut pair_cnt = 0u64;
        let mut best_idx = members[0];
        let mut best_avg = f32::NEG_INFINITY;
        for &i in &members {
            let mut sum = 0.0f32;
            for &j in &members {
                if i == j {
                    continue;
                }
                let c = dot_f16(&items[i].1, &items[j].1);
                sum += c;
                if i < j {
                    pair_sum += c as f64;
                    pair_cnt += 1;
                }
            }
            let avg = sum / (members.len() - 1) as f32;
            if avg > best_avg {
                best_avg = avg;
                best_idx = i;
            }
        }
        let mean_similarity = if pair_cnt > 0 {
            (pair_sum / pair_cnt as f64) as f32
        } else {
            0.0
        };
        let rep_hash = items[best_idx].0.clone();
        let member_objs: Vec<ClusterMember> = members
            .iter()
            .map(|&i| {
                let hash = items[i].0.clone();
                let ps = paths.get(&hash).cloned().unwrap_or_default();
                ClusterMember { hash, paths: ps }
            })
            .collect();
        let representative = member_objs
            .iter()
            .find(|m| m.hash == rep_hash)
            .and_then(|m| m.paths.first())
            .cloned()
            .unwrap_or_default();

        let dir = out.join("Groups").join(&id);
        let run_op_id = new_op_id();
        for m in &member_objs {
            for src_path in &m.paths {
                progress.inc(1);
                let src = Path::new(src_path);
                let Some((root_id, rel)) = locate(&roots, src_path) else {
                    report.errors.push(ClusterError::new(
                        ErrorCode::NotFound,
                        "root",
                        src_path.clone(),
                        "no scan root matches this path",
                    ));
                    continue;
                };
                if !src.exists() {
                    report.errors.push(ClusterError::new(
                        ErrorCode::SourceMissing,
                        "missing",
                        src_path.clone(),
                        "source file not found",
                    ));
                    continue;
                }
                let dst = dir.join(root_id).join(&rel);
                if dst.exists() {
                    report.skipped += 1;
                    continue;
                }
                let dst_str = dst.to_string_lossy().into_owned();
                let op = format!("cluster:{id}");
                let op_id = run_op_id.clone();
                let jid =
                    match journal_start_with_op_id(cat, &op_id, &op, src_path, &dst_str, &m.hash) {
                        Ok(id) => id,
                        Err(e) => {
                            report.errors.push(ClusterError::new(
                                error_code(&e),
                                "journal_intent",
                                src_path.clone(),
                                format!("{e:#}"),
                            ));
                            continue;
                        }
                    };
                match place(src, &dst) {
                    Ok(action) => {
                        if let Some(parent) = dst.parent() {
                            synced_dirs.insert(parent.to_path_buf());
                        }
                        if action == "hardlinked" {
                            report.hardlinked += 1;
                        } else {
                            report.copied += 1;
                        }
                        if let Err(e) = journal_finish(
                            cat,
                            &opts.state,
                            jid,
                            &op_id,
                            &op,
                            "cluster",
                            src_path,
                            &dst_str,
                            &m.hash,
                            "ok",
                        ) {
                            report.errors.push(ClusterError::new(
                                error_code(&e),
                                "journal_finish",
                                src_path.clone(),
                                format!("{e:#}"),
                            ));
                        }
                    }
                    Err(e) => {
                        let _ = journal_finish(
                            cat,
                            &opts.state,
                            jid,
                            &op_id,
                            &op,
                            "cluster",
                            src_path,
                            &dst_str,
                            &m.hash,
                            "failed",
                        );
                        report.errors.push(ClusterError::new(
                            error_code(&e),
                            "place",
                            src_path.clone(),
                            format!("{e:#}"),
                        ));
                    }
                }
            }
        }

        report.clusters.push(Cluster {
            id,
            size: members.len(),
            representative_hash: rep_hash,
            representative,
            mean_similarity,
            members: member_objs,
        });
    }
    report.clusters.sort_by(|a, b| a.id.cmp(&b.id));
    report.singletons = report.vectors - report.clustered_vectors;

    crate::fsutil::sync_dirs(&synced_dirs)?;
    let manifest = opts.state.join("manifests").join("cluster.json");
    report.elapsed_ms = start.elapsed().as_millis();
    crate::fsutil::atomic_write(
        &manifest,
        format!("{}\n", serde_json::to_string_pretty(&report)?).as_bytes(),
    )?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn norm(v: &[f32]) -> Vec<half::f16> {
        let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        v.iter().map(|x| half::f16::from_f32(x / n)).collect()
    }

    #[test]
    fn mutual_neighbor_clusters_separate_groups() {
        let items = vec![
            ("a".to_string(), norm(&[1.0, 0.0, 0.0, 0.0])),
            ("b".to_string(), norm(&[0.99, 0.14, 0.0, 0.0])),
            ("c".to_string(), norm(&[0.0, 1.0, 0.0, 0.0])),
            ("d".to_string(), norm(&[0.14, 0.99, 0.0, 0.0])),
            ("e".to_string(), norm(&[0.0, 0.0, 1.0, 0.0])),
        ];
        let groups = find_components(&items, 3, 0.8, None, &Progress::noop()).unwrap();
        let multi: Vec<&Vec<usize>> = groups.iter().filter(|g| g.len() > 1).collect();
        assert_eq!(multi.len(), 2);
        assert_eq!(multi[0], &vec![0, 1]);
        assert_eq!(multi[1], &vec![2, 3]);
    }

    #[test]
    fn mutual_neighbor_blocks_non_mutual_bridge() {
        // a's top-1 is b, but b's top-1 is c, so a-b is not mutual.
        let items = vec![
            ("a".to_string(), norm(&[1.0, 0.0])),
            ("b".to_string(), norm(&[0.8, 0.6])),
            ("c".to_string(), norm(&[0.6, 0.8])),
        ];
        let groups = find_components(&items, 1, 0.5, None, &Progress::noop()).unwrap();
        let multi: Vec<&Vec<usize>> = groups.iter().filter(|g| g.len() > 1).collect();
        assert_eq!(multi.len(), 1);
        assert_eq!(multi[0], &vec![1, 2]);
    }

    #[test]
    fn cluster_id_is_stable() {
        assert_eq!(cluster_id(&["a", "b"]), cluster_id(&["a", "b"]));
        assert_ne!(cluster_id(&["a", "b"]), cluster_id(&["a", "c"]));
    }
}
