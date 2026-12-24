use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::catalog::Catalog;
use crate::dedup;
use crate::fsutil;
use crate::progress::Progress;
use crate::scan::scan_with_out;

#[derive(Debug, Deserialize)]
struct LabelSet {
    #[serde(default)]
    version: Option<u32>,
    items: Vec<LabelItem>,
}

#[derive(Debug, Deserialize)]
struct LabelItem {
    id: String,
    #[serde(default = "default_kind")]
    kind: String,
    files: Vec<String>,
}

fn default_kind() -> String {
    "singleton".into()
}

#[derive(Debug, Serialize)]
pub struct TruthKindMetric {
    pub kind: String,
    pub items: usize,
    pub positive_pairs: u64,
    pub detected_pairs: u64,
    pub missed_pairs: u64,
    pub miss_rate: f64,
    pub missed_examples: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct PredictedKindMetric {
    pub kind: String,
    pub groups: usize,
    pub predicted_pairs: u64,
    pub true_positive_pairs: u64,
    pub false_positive_pairs: u64,
    pub precision: Option<f64>,
    pub false_positive_rate: f64,
    pub false_positive_examples: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct EvalReport {
    pub set: String,
    pub labels_version: Option<u32>,
    pub files: usize,
    pub unlabeled_files: usize,
    pub truth_items: usize,
    pub negative_files: usize,
    pub positive_pairs: u64,
    pub negative_pairs: u64,
    pub predicted_pairs: u64,
    pub detected_pairs: u64,
    pub missed_pairs: u64,
    pub miss_rate: f64,
    pub true_positive_pairs: u64,
    pub false_positive_pairs: u64,
    pub precision: Option<f64>,
    pub false_positive_rate: f64,
    pub truth: Vec<TruthKindMetric>,
    pub predicted: Vec<PredictedKindMetric>,
    pub plan_errors: usize,
    pub elapsed_ms: u128,
}

type PairKey = (String, String);

fn pair_key(a: &str, b: &str) -> PairKey {
    if a <= b {
        (a.to_string(), b.to_string())
    } else {
        (b.to_string(), a.to_string())
    }
}

fn rel_display(set: &Path, path: &str) -> String {
    Path::new(path)
        .strip_prefix(set)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.to_string())
}

fn combinations(paths: &[String]) -> Vec<PairKey> {
    let mut out = Vec::new();
    for i in 0..paths.len() {
        for j in (i + 1)..paths.len() {
            out.push(pair_key(&paths[i], &paths[j]));
        }
    }
    out
}

fn rate(num: u64, den: u64) -> f64 {
    if den == 0 {
        0.0
    } else {
        num as f64 / den as f64
    }
}

fn precision(tp: u64, fp: u64) -> Option<f64> {
    let pred = tp + fp;
    if pred == 0 {
        None
    } else {
        Some(tp as f64 / pred as f64)
    }
}

/// Evaluate dedup groups against `<set>/labels.json`.
pub fn evaluate(set: &Path, progress: &Progress) -> Result<EvalReport> {
    let start = Instant::now();
    if !set.is_dir() {
        bail!("eval set {} is not a directory", set.display());
    }
    let set_abs = fsutil::resolve_existing(set);
    let labels_path = set_abs.join("labels.json");
    let text = fs::read_to_string(&labels_path)
        .with_context(|| format!("read {}", labels_path.display()))?;
    let labels: LabelSet =
        serde_json::from_str(&text).with_context(|| format!("parse {}", labels_path.display()))?;
    if labels.items.is_empty() {
        bail!("{} has no items", labels_path.display());
    }

    let nsec = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("sift-eval-{}-{nsec}", std::process::id()));
    fs::create_dir_all(&tmp)?;
    let result = (|| -> Result<EvalReport> {
        let mut cat = Catalog::open(&tmp.join("catalog.sqlite"))?;
        scan_with_out(
            &mut cat,
            std::slice::from_ref(&set_abs),
            &tmp,
            None,
            progress,
        )?;
        let rows = cat.dedup_rows()?;
        let scanned: BTreeSet<String> = rows.iter().map(|r| r.path.clone()).collect();

        // Map canonical file path -> (item index, truth kind).
        let mut file_item: HashMap<String, (usize, String)> = HashMap::new();
        let mut item_files: Vec<Vec<String>> = vec![Vec::new(); labels.items.len()];
        let mut item_kinds: Vec<String> = Vec::with_capacity(labels.items.len());
        let mut seen_ids: BTreeSet<String> = BTreeSet::new();
        for (idx, item) in labels.items.iter().enumerate() {
            if item.id.is_empty() || !seen_ids.insert(item.id.clone()) {
                bail!("label item id {:?} is empty or duplicated", item.id);
            }
            if item.files.is_empty() {
                bail!("label item {} has no files", item.id);
            }
            item_kinds.push(item.kind.clone());
            for rel in &item.files {
                let resolved = set_abs.join(rel);
                let canon = resolved
                    .canonicalize()
                    .with_context(|| format!("label item {}: missing {}", item.id, rel))?;
                if !canon.starts_with(&set_abs) {
                    bail!("label item {}: {} is outside the set", item.id, rel);
                }
                if !canon.is_file() {
                    bail!("label item {}: {} is not a file", item.id, rel);
                }
                let p = canon.to_string_lossy().into_owned();
                if !scanned.contains(&p) {
                    bail!(
                        "label item {}: {} was not scanned (unsupported or unreadable)",
                        item.id,
                        rel
                    );
                }
                if file_item
                    .insert(p.clone(), (idx, item.kind.clone()))
                    .is_some()
                {
                    bail!("{} is listed in more than one label item", rel);
                }
                item_files[idx].push(p);
            }
        }
        let unlabeled = scanned.len() - file_item.len();

        let mut truth_pairs: HashMap<PairKey, String> = HashMap::new();
        let mut truth_kind_items: BTreeMap<String, usize> = BTreeMap::new();
        let mut truth_kind_pairs: BTreeMap<String, u64> = BTreeMap::new();
        for (idx, files) in item_files.iter().enumerate() {
            let kind = item_kinds[idx].clone();
            *truth_kind_items.entry(kind.clone()).or_default() += 1;
            for key in combinations(files) {
                truth_pairs.insert(key, kind.clone());
                *truth_kind_pairs.entry(kind.clone()).or_default() += 1;
            }
        }

        let kinds: Vec<String> = ["exact", "creation", "resized", "similar", "video"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let plan = dedup::plan(&mut cat, &kinds, &tmp.join("frames"), progress)?;

        let mut pred_pairs: HashMap<PairKey, BTreeSet<String>> = HashMap::new();
        let mut pred_groups_by_kind: BTreeMap<String, usize> = BTreeMap::new();
        let mut pred_pair_count_by_kind: BTreeMap<String, u64> = BTreeMap::new();
        for group in &plan.groups {
            *pred_groups_by_kind.entry(group.kind.clone()).or_default() += 1;
            let mut paths = vec![group.keeper.path.clone()];
            paths.extend(group.copies.iter().map(|c| c.path.clone()));
            for key in combinations(&paths) {
                pred_pairs
                    .entry(key)
                    .or_default()
                    .insert(group.kind.clone());
            }
        }
        for kinds_set in pred_pairs.values() {
            for k in kinds_set {
                *pred_pair_count_by_kind.entry(k.clone()).or_default() += 1;
            }
        }

        let total_files = scanned.len() as u64;
        let total_pairs = total_files.saturating_mul(total_files.saturating_sub(1)) / 2;
        let truth_pair_count = truth_pairs.len() as u64;
        let negative_pairs = total_pairs.saturating_sub(truth_pair_count);

        // Truth metrics per label kind.
        let mut truth_metrics = Vec::new();
        for (kind, kind_items) in &truth_kind_items {
            let pos = *truth_kind_pairs.get(kind).unwrap_or(&0);
            let mut detected = 0u64;
            let mut missed_examples = Vec::new();
            for (key, k) in &truth_pairs {
                if k != kind {
                    continue;
                }
                if pred_pairs.contains_key(key) {
                    detected += 1;
                } else if missed_examples.len() < 5 {
                    missed_examples.push(format!(
                        "{} | {}",
                        rel_display(&set_abs, &key.0),
                        rel_display(&set_abs, &key.1)
                    ));
                }
            }
            let missed = pos - detected;
            truth_metrics.push(TruthKindMetric {
                kind: kind.clone(),
                items: *kind_items,
                positive_pairs: pos,
                detected_pairs: detected,
                missed_pairs: missed,
                miss_rate: rate(missed, pos),
                missed_examples,
            });
        }

        // Predicted metrics per predicted kind.
        let mut pred_metrics = Vec::new();
        for (kind, groups) in &pred_groups_by_kind {
            let mut tp = 0u64;
            let mut fp = 0u64;
            let mut fp_examples = Vec::new();
            for (key, kinds_set) in &pred_pairs {
                if !kinds_set.contains(kind) {
                    continue;
                }
                if truth_pairs.contains_key(key) {
                    tp += 1;
                } else {
                    fp += 1;
                    if fp_examples.len() < 5 {
                        fp_examples.push(format!(
                            "{} | {}",
                            rel_display(&set_abs, &key.0),
                            rel_display(&set_abs, &key.1)
                        ));
                    }
                }
            }
            let predicted = tp + fp;
            pred_metrics.push(PredictedKindMetric {
                kind: kind.clone(),
                groups: *groups,
                predicted_pairs: predicted,
                true_positive_pairs: tp,
                false_positive_pairs: fp,
                precision: precision(tp, fp),
                false_positive_rate: rate(fp, negative_pairs),
                false_positive_examples: fp_examples,
            });
        }

        // Overall pair metrics (any predicted kind counts as detected).
        let detected_pairs = truth_pairs
            .keys()
            .filter(|k| pred_pairs.contains_key(*k))
            .count() as u64;
        let missed_pairs = truth_pair_count - detected_pairs;
        let tp_total = pred_pairs
            .keys()
            .filter(|k| truth_pairs.contains_key(*k))
            .count() as u64;
        let fp_total = pred_pairs.len() as u64 - tp_total;
        let predicted_pairs = pred_pairs.len() as u64;

        Ok(EvalReport {
            set: set_abs.to_string_lossy().into_owned(),
            labels_version: labels.version,
            files: scanned.len(),
            unlabeled_files: unlabeled,
            truth_items: labels.items.len(),
            negative_files: labels.items.iter().filter(|i| i.files.len() < 2).count(),
            positive_pairs: truth_pair_count,
            negative_pairs,
            predicted_pairs,
            detected_pairs,
            missed_pairs,
            miss_rate: rate(missed_pairs, truth_pair_count),
            true_positive_pairs: tp_total,
            false_positive_pairs: fp_total,
            precision: precision(tp_total, fp_total),
            false_positive_rate: rate(fp_total, negative_pairs),
            truth: truth_metrics,
            predicted: pred_metrics,
            plan_errors: plan.errors.len(),
            elapsed_ms: start.elapsed().as_millis(),
        })
    })();
    let _ = fs::remove_dir_all(&tmp);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::SystemTime;

    fn tmpdir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sift-eval-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn eval_scores_exact_and_false_positive_shapes() {
        let dir = tmpdir("simple");
        fs::write(dir.join("a.jpg"), b"same").unwrap();
        fs::write(dir.join("b.jpg"), b"same").unwrap();
        fs::write(dir.join("c.jpg"), b"other").unwrap();
        let labels = serde_json::json!({
            "version": 1,
            "items": [
                {"id": "e1", "kind": "exact", "files": ["a.jpg", "b.jpg"]},
                {"id": "n1", "kind": "singleton", "files": ["c.jpg"]}
            ]
        });
        fs::write(
            dir.join("labels.json"),
            serde_json::to_string_pretty(&labels).unwrap(),
        )
        .unwrap();
        let r = evaluate(&dir, &Progress::noop()).unwrap();
        assert_eq!(r.files, 3);
        assert_eq!(r.unlabeled_files, 0);
        assert_eq!(r.positive_pairs, 1);
        assert_eq!(r.detected_pairs, 1);
        assert_eq!(r.missed_pairs, 0);
        assert_eq!(r.false_positive_pairs, 0);
        let exact = r.truth.iter().find(|t| t.kind == "exact").unwrap();
        assert_eq!(exact.miss_rate, 0.0);
        let predicted = r.predicted.iter().find(|p| p.kind == "exact").unwrap();
        assert_eq!(predicted.true_positive_pairs, 1);
        assert_eq!(predicted.false_positive_pairs, 0);
        assert_eq!(predicted.precision, Some(1.0));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn eval_reports_missed_pair() {
        let dir = tmpdir("miss");
        fs::write(dir.join("a.jpg"), b"a").unwrap();
        fs::write(dir.join("b.jpg"), b"b").unwrap();
        let labels = serde_json::json!({
            "items": [{"id": "e1", "kind": "exact", "files": ["a.jpg", "b.jpg"]}]
        });
        fs::write(
            dir.join("labels.json"),
            serde_json::to_string(&labels).unwrap(),
        )
        .unwrap();
        let r = evaluate(&dir, &Progress::noop()).unwrap();
        assert_eq!(r.positive_pairs, 1);
        assert_eq!(r.missed_pairs, 1);
        assert_eq!(r.miss_rate, 1.0);
        assert_eq!(r.truth[0].missed_examples.len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn eval_rejects_duplicate_label_and_missing_file() {
        let dir = tmpdir("bad");
        fs::write(dir.join("a.jpg"), b"a").unwrap();
        let labels = serde_json::json!({
            "items": [
                {"id": "x", "kind": "exact", "files": ["a.jpg"]},
                {"id": "y", "kind": "exact", "files": ["a.jpg"]}
            ]
        });
        fs::write(
            dir.join("labels.json"),
            serde_json::to_string(&labels).unwrap(),
        )
        .unwrap();
        assert!(evaluate(&dir, &Progress::noop()).is_err());
        let labels = serde_json::json!({
            "items": [{"id": "x", "kind": "exact", "files": ["missing.jpg"]}]
        });
        fs::write(
            dir.join("labels.json"),
            serde_json::to_string(&labels).unwrap(),
        )
        .unwrap();
        assert!(evaluate(&dir, &Progress::noop()).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
