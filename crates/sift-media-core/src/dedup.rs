#![allow(non_upper_case_globals)]
use anyhow::Result;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::catalog::{Catalog, VideoFrameSig};
use crate::error::{ErrorCode, ErrorRecord, coded, error_code};
use crate::progress::Progress;
use crate::signature::{Signature, compute};
use std::path::{Path, PathBuf};

pub const resized_max_bits: u32 = 4;
pub const resized_max_mad: f32 = 0.5;
pub const aspect_tolerance: f32 = 0.01;
pub const similar_max_bits: u32 = 12;
pub const video_max_bits: u32 = 8;
pub const video_max_mad: f32 = 4.0;
pub const video_aspect_tolerance: f32 = 0.02;
const degenerate_bits: u32 = 6;

pub const PLAN_SCHEMA_VERSION: u32 = 2;
pub const POLICY_VERSION: u32 = 1;
pub const ALGORITHM_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MatchThresholds {
    pub resized_max_bits: u32,
    pub resized_max_mad: f32,
    pub aspect_tolerance: f32,
    pub similar_max_bits: u32,
    pub video_max_bits: u32,
    pub video_max_mad: f32,
    pub video_aspect_tolerance: f32,
    pub degenerate_bits: u32,
}

impl Default for MatchThresholds {
    fn default() -> Self {
        Self {
            resized_max_bits,
            resized_max_mad,
            aspect_tolerance,
            similar_max_bits,
            video_max_bits,
            video_max_mad,
            video_aspect_tolerance,
            degenerate_bits,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRef {
    pub path: String,
    pub size: i64,
    pub mtime_ns: i64,
    #[serde(default)]
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub kind: String,
    pub hash: String,
    pub keeper: FileRef,
    pub copies: Vec<FileRef>,
    #[serde(default)]
    pub review_only: bool,
}

pub type PlanError = ErrorRecord;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Plan {
    pub schema_version: u32,
    pub policy_version: u32,
    pub algorithm_version: u32,
    pub kinds: Vec<String>,
    pub roots: Vec<String>,
    pub thresholds: MatchThresholds,
    pub groups: Vec<Group>,
    pub files_in_groups: usize,
    pub copies: usize,
    pub bytes_reclaimable: i64,
    pub errors: Vec<PlanError>,
    pub digest: String,
}

impl Plan {
    /// Stamp current schema/policy/algorithm/threshold metadata and compute the digest.
    pub fn seal(&mut self, roots: Vec<String>) {
        self.schema_version = PLAN_SCHEMA_VERSION;
        self.policy_version = POLICY_VERSION;
        self.algorithm_version = ALGORITHM_VERSION;
        self.thresholds = MatchThresholds::default();
        self.roots = roots;
        self.roots.sort();
        for group in &mut self.groups {
            group.review_only = !can_auto_act(&group.kind);
        }
        self.files_in_groups = self.groups.iter().map(|g| 1 + g.copies.len()).sum();
        self.copies = self
            .groups
            .iter()
            .filter(|g| !g.review_only)
            .map(|g| g.copies.len())
            .sum();
        self.bytes_reclaimable = self
            .groups
            .iter()
            .filter(|g| !g.review_only)
            .flat_map(|g| g.copies.iter())
            .map(|c| c.size)
            .sum();
        self.digest = self.compute_digest();
    }

    pub fn compute_digest(&self) -> String {
        fn bytes(h: &mut blake3::Hasher, b: &[u8]) {
            h.update(&(b.len() as u64).to_le_bytes());
            h.update(b);
        }
        fn text(h: &mut blake3::Hasher, s: &str) {
            bytes(h, s.as_bytes());
        }
        fn file_ref(h: &mut blake3::Hasher, f: &FileRef) {
            text(h, &f.path);
            h.update(&f.size.to_le_bytes());
            h.update(&f.mtime_ns.to_le_bytes());
            text(h, &f.hash);
        }
        let mut h = blake3::Hasher::new();
        h.update(b"sift-dedup-plan-digest-v1\0");
        h.update(&self.schema_version.to_le_bytes());
        h.update(&self.policy_version.to_le_bytes());
        h.update(&self.algorithm_version.to_le_bytes());
        let t = &self.thresholds;
        h.update(&t.resized_max_bits.to_le_bytes());
        h.update(&t.resized_max_mad.to_bits().to_le_bytes());
        h.update(&t.aspect_tolerance.to_bits().to_le_bytes());
        h.update(&t.similar_max_bits.to_le_bytes());
        h.update(&t.video_max_bits.to_le_bytes());
        h.update(&t.video_max_mad.to_bits().to_le_bytes());
        h.update(&t.video_aspect_tolerance.to_bits().to_le_bytes());
        h.update(&t.degenerate_bits.to_le_bytes());
        h.update(&(self.kinds.len() as u64).to_le_bytes());
        for k in &self.kinds {
            text(&mut h, k);
        }
        h.update(&(self.roots.len() as u64).to_le_bytes());
        for r in &self.roots {
            text(&mut h, r);
        }
        h.update(&(self.groups.len() as u64).to_le_bytes());
        for g in &self.groups {
            text(&mut h, &g.kind);
            text(&mut h, &g.hash);
            h.update(&[u8::from(g.review_only)]);
            file_ref(&mut h, &g.keeper);
            h.update(&(g.copies.len() as u64).to_le_bytes());
            for c in &g.copies {
                file_ref(&mut h, c);
            }
        }
        h.update(&(self.files_in_groups as u64).to_le_bytes());
        h.update(&(self.copies as u64).to_le_bytes());
        h.update(&self.bytes_reclaimable.to_le_bytes());
        h.update(&(self.errors.len() as u64).to_le_bytes());
        for e in &self.errors {
            text(&mut h, &e.path);
            text(&mut h, &e.stage);
            text(&mut h, &e.error);
        }
        h.finalize().to_hex().to_string()
    }

    pub fn validate_static(&self) -> Result<()> {
        const KNOWN: [&str; 5] = ["exact", "creation", "resized", "similar", "video"];
        if self.schema_version != PLAN_SCHEMA_VERSION {
            return Err(coded(
                ErrorCode::SourceChanged,
                format!(
                    "unsupported dedup plan schema version {} (expected {}); rerun `sift dedup plan`",
                    self.schema_version, PLAN_SCHEMA_VERSION
                ),
            ));
        }
        if self.policy_version != POLICY_VERSION {
            return Err(coded(
                ErrorCode::SourceChanged,
                format!(
                    "dedup plan policy version {} differs from current {}; rerun `sift dedup plan`",
                    self.policy_version, POLICY_VERSION
                ),
            ));
        }
        if self.algorithm_version != ALGORITHM_VERSION {
            return Err(coded(
                ErrorCode::SourceChanged,
                format!(
                    "dedup plan algorithm version {} differs from current {}; rerun `sift dedup plan`",
                    self.algorithm_version, ALGORITHM_VERSION
                ),
            ));
        }
        if self.thresholds != MatchThresholds::default() {
            return Err(coded(
                ErrorCode::SourceChanged,
                "dedup plan thresholds differ from the current matcher; rerun `sift dedup plan`",
            ));
        }
        if self.digest.is_empty() || self.compute_digest() != self.digest {
            return Err(coded(
                ErrorCode::SourceChanged,
                "dedup plan digest mismatch; plan is stale or was edited; rerun `sift dedup plan`",
            ));
        }
        if self.kinds.is_empty() || self.kinds.iter().any(|k| !KNOWN.contains(&k.as_str())) {
            return Err(coded(
                ErrorCode::SourceChanged,
                "dedup plan has invalid kinds; rerun `sift dedup plan`",
            ));
        }
        for g in &self.groups {
            if !KNOWN.contains(&g.kind.as_str()) || !self.kinds.contains(&g.kind) {
                return Err(coded(
                    ErrorCode::SourceChanged,
                    format!(
                        "dedup plan group for {} has invalid kind {:?}; rerun `sift dedup plan`",
                        g.keeper.path, g.kind
                    ),
                ));
            }
            if g.review_only != !can_auto_act(&g.kind) {
                return Err(coded(
                    ErrorCode::SourceChanged,
                    format!(
                        "dedup plan group for {} has review_only inconsistent with kind {}; rerun `sift dedup plan`",
                        g.keeper.path, g.kind
                    ),
                ));
            }
            if g.keeper.hash.is_empty() || g.copies.iter().any(|c| c.hash.is_empty()) {
                return Err(coded(
                    ErrorCode::SourceChanged,
                    format!(
                        "dedup plan group for {} is missing content hashes; rerun `sift dedup plan`",
                        g.keeper.path
                    ),
                ));
            }
        }
        Ok(())
    }
}

/// Validate plan integrity, digest, roots, policy, and catalog hashes before mutation.
pub fn validate_plan(plan: &Plan, cat: &Catalog) -> Result<()> {
    plan.validate_static()?;
    let mut roots: Vec<String> = cat.roots()?.into_iter().map(|(_, p)| p).collect();
    roots.sort();
    if plan.roots != roots {
        return Err(coded(
            ErrorCode::SourceChanged,
            "dedup plan scan roots differ from the catalog; rerun `sift dedup plan`",
        ));
    }
    let rows: HashMap<String, (String, i64, i64)> = cat
        .dedup_rows()?
        .into_iter()
        .map(|r| (r.path, (r.hash, r.size, r.mtime_ns)))
        .collect();
    for g in &plan.groups {
        for f in std::iter::once(&g.keeper).chain(g.copies.iter()) {
            // A previously applied copy may have moved out of its plan path; apply/clean
            // handle missing sources from here. Compare identity only when cataloged.
            let Some((hash, size, mtime)) = rows.get(&f.path) else {
                continue;
            };
            if hash != &f.hash || *size != f.size || *mtime != f.mtime_ns {
                return Err(coded(
                    ErrorCode::SourceChanged,
                    format!(
                        "dedup plan is stale for {}; rescan and rerun `sift dedup plan`",
                        f.path
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// Only full-hash exact copies may be staged or trashed without per-copy review.
pub fn can_auto_act(kind: &str) -> bool {
    kind == "exact"
}

#[derive(Debug, Clone)]
pub struct Row {
    pub path: String,
    pub hash: String,
    pub size: i64,
    pub mtime_ns: i64,
}

fn file_ref(r: &Row) -> FileRef {
    FileRef {
        path: r.path.clone(),
        size: r.size,
        mtime_ns: r.mtime_ns,
        hash: r.hash.clone(),
    }
}

fn hamming(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

fn degenerate(h: u64) -> bool {
    hamming(h, 0) <= degenerate_bits || hamming(h, u64::MAX) <= degenerate_bits
}

// larger bytes, older mtime, smaller path
fn keeper_cmp(a: &Row, b: &Row) -> std::cmp::Ordering {
    b.size
        .cmp(&a.size)
        .then(a.mtime_ns.cmp(&b.mtime_ns))
        .then(a.path.cmp(&b.path))
}

pub fn plan_exact(rows: &[Row]) -> Vec<Group> {
    let mut by_hash: HashMap<&str, Vec<&Row>> = HashMap::new();
    for r in rows {
        if !r.hash.is_empty() {
            by_hash.entry(&r.hash).or_default().push(r);
        }
    }
    let mut groups = Vec::new();
    for (hash, mut files) in by_hash {
        if files.len() < 2 {
            continue;
        }
        files.sort_by(|a, b| keeper_cmp(a, b));
        let keeper = files[0];
        let copies: Vec<FileRef> = files[1..].iter().map(|r| file_ref(r)).collect();
        groups.push(Group {
            kind: "exact".into(),
            hash: hash.into(),
            keeper: file_ref(keeper),
            copies,
            review_only: false,
        });
    }
    groups
}

/// Google Takeout creation name (`a-edited.jpg` -> `a.jpg`), case variants kept.
fn original_names(file_name: &str) -> Vec<String> {
    let (stem, ext) = match file_name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, Some(ext)),
        _ => (file_name, None),
    };
    let (stem, counter) = split_counter(stem);
    let suffixes = ["-edited", "-EFFECTS", "-SMILE"];
    let Some(base) = suffixes
        .iter()
        .find_map(|s| stem.strip_suffix(s))
        .filter(|b| !b.is_empty())
    else {
        return Vec::new();
    };
    let full = format!("{base}{counter}");
    let mut stems = vec![full];
    if !counter.is_empty() {
        stems.push(base.to_string());
    }
    let mut names = Vec::new();
    for stem in stems {
        match ext {
            Some(e) => {
                for variant in [e.to_string(), e.to_uppercase(), e.to_lowercase()] {
                    let n = format!("{stem}.{variant}");
                    if !names.contains(&n) {
                        names.push(n);
                    }
                }
            }
            None => {
                if !names.contains(&stem) {
                    names.push(stem);
                }
            }
        }
    }
    names
}

fn split_counter(stem: &str) -> (&str, &str) {
    if let Some(open) = stem.strip_suffix(')').and_then(|s| s.rfind('(')) {
        let digits = &stem[open + 1..stem.len() - 1];
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            return (&stem[..open], &stem[open..]);
        }
    }
    (stem, "")
}

fn creation_pairs(rows: &[Row]) -> Vec<(String, String)> {
    let by_path: HashMap<&str, &str> = rows
        .iter()
        .map(|r| (r.path.as_str(), r.hash.as_str()))
        .collect();
    let mut edits = HashSet::new();
    let mut pairs = Vec::new();
    for r in rows {
        let path = std::path::Path::new(&r.path);
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let names = original_names(name);
        if names.is_empty() {
            continue;
        }
        let mut found = None;
        for n in names {
            let candidate = path.with_file_name(n).to_string_lossy().into_owned();
            if let Some(orig_hash) = by_path.get(candidate.as_str())
                && *orig_hash != r.hash.as_str()
            {
                found = Some(candidate);
                break;
            }
        }
        if let Some(orig) = found
            && edits.insert(r.path.clone())
        {
            pairs.push((orig, r.path.clone()));
        }
    }
    pairs.sort();
    pairs
}

fn creation_groups(rows: &[Row]) -> Vec<Group> {
    let by_path: HashMap<&str, &Row> = rows.iter().map(|r| (r.path.as_str(), r)).collect();
    let mut by_original: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut edits = HashSet::new();
    for (original, edit) in creation_pairs(rows) {
        edits.insert(edit.clone());
        by_original.entry(original).or_default().push(edit);
    }
    let mut groups = Vec::new();
    for (original, mut made) in by_original {
        let Some(orig) = by_path.get(original.as_str()) else {
            continue;
        };
        made.sort();
        let copies: Vec<FileRef> = made
            .iter()
            .filter_map(|p| by_path.get(p.as_str()).map(|r| file_ref(r)))
            .collect();
        if copies.is_empty() {
            continue;
        }
        groups.push(Group {
            kind: "creation".into(),
            hash: orig.hash.clone(),
            keeper: file_ref(orig),
            copies,
            review_only: true,
        });
    }
    groups
}

/// Confirm two fingerprints are the same picture at different sizes.
fn confirms(a: &Signature, b: &Signature) -> bool {
    let ratio = a.aspect() / b.aspect();
    a.pixels() != b.pixels()
        && (ratio - 1.0).abs() <= aspect_tolerance
        && crate::signature::signature_mad(&a.luma, &b.luma) <= resized_max_mad
}

/// Multi-index banding: fingerprints within `threshold` agree on at least one
/// slice, so only pairs sharing a slice are compared.
fn candidate_pairs(hashes: &[u64], threshold: u32) -> Vec<(usize, usize)> {
    let slices = threshold + 1;
    let width = 64_u32.div_ceil(slices);
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    let mut start = 0u32;
    for _ in 0..slices {
        if start >= 64 {
            break;
        }
        let shift = start;
        let this_width = width.min(64 - start);
        let mask = if this_width >= 64 {
            u64::MAX
        } else {
            (1u64 << this_width) - 1
        };
        start += width;
        let mut buckets: HashMap<u64, Vec<usize>> = HashMap::new();
        for (i, h) in hashes.iter().enumerate() {
            buckets.entry((h >> shift) & mask).or_default().push(i);
        }
        for bucket in buckets.values() {
            for x in 0..bucket.len() {
                for &b in &bucket[x + 1..] {
                    let a = bucket[x];
                    if seen.contains(&(a, b)) {
                        continue;
                    }
                    if hamming(hashes[a], hashes[b]) <= threshold {
                        seen.insert((a, b));
                    }
                }
            }
        }
    }
    let mut pairs: Vec<(usize, usize)> = seen.into_iter().collect();
    pairs.sort_unstable();
    pairs
}

struct Rep<'a> {
    row: &'a Row,
    sig: &'a Signature,
}

fn reps<'a>(
    rows: &'a [Row],
    sigs: &'a HashMap<String, Signature>,
    edits: &HashSet<String>,
    canonical: &HashMap<String, &'a Row>,
) -> Vec<Rep<'a>> {
    let mut reps = Vec::new();
    for row in canonical.values() {
        if edits.contains(&row.path) || row.path.is_empty() {
            continue;
        }
        let Some(sig) = sigs.get(&row.hash) else {
            continue;
        };
        if degenerate(sig.dhash) {
            continue;
        }
        reps.push(Rep { row, sig });
    }
    let _ = rows;
    reps.sort_by(|a, b| a.row.path.cmp(&b.row.path));
    reps
}

fn resized_groups<'a>(reps: &[Rep<'a>]) -> Vec<Group> {
    let hashes: Vec<u64> = reps.iter().map(|r| r.sig.dhash).collect();
    let pairs = candidate_pairs(&hashes, resized_max_bits);
    let mut parent: Vec<usize> = (0..reps.len()).collect();
    fn find(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    for &(a, b) in &pairs {
        if !confirms(reps[a].sig, reps[b].sig) {
            continue;
        }
        let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
        if ra != rb {
            parent[ra] = rb;
        }
    }
    let mut comps: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..reps.len() {
        let r = find(&mut parent, i);
        comps.entry(r).or_default().push(i);
    }
    let mut groups = Vec::new();
    for mut members in comps.into_values() {
        if members.len() < 2 {
            continue;
        }
        members.sort_by(|&a, &b| {
            reps[b]
                .sig
                .pixels()
                .cmp(&reps[a].sig.pixels())
                .then(keeper_cmp(reps[a].row, reps[b].row))
        });
        let keeper = &reps[members[0]];
        let mut copies = Vec::new();
        for &m in &members[1..] {
            // a chain must not join two pictures: verify against keeper only
            if confirms(keeper.sig, reps[m].sig) {
                copies.push(file_ref(reps[m].row));
            }
        }
        if copies.is_empty() {
            continue;
        }
        groups.push(Group {
            kind: "resized".into(),
            hash: format!("{:016x}", keeper.sig.dhash),
            keeper: file_ref(keeper.row),
            copies,
            review_only: true,
        });
    }
    groups
}

fn similar_groups<'a>(reps: &[Rep<'a>]) -> Vec<Group> {
    let hashes: Vec<u64> = reps.iter().map(|r| r.sig.dhash).collect();
    let pairs = candidate_pairs(&hashes, similar_max_bits);
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); reps.len()];
    for &(a, b) in &pairs {
        adj[a].push(b);
        adj[b].push(a);
    }
    for a in adj.iter_mut() {
        a.sort_unstable();
    }
    let mut visited = vec![false; reps.len()];
    let mut groups = Vec::new();
    for i in 0..reps.len() {
        if visited[i] || degenerate(reps[i].sig.dhash) {
            continue;
        }
        visited[i] = true;
        let mut members = vec![i];
        for &j in &adj[i] {
            if j > i && !visited[j] && hamming(hashes[i], hashes[j]) <= similar_max_bits {
                visited[j] = true;
                members.push(j);
            }
        }
        if members.len() < 2 {
            continue;
        }
        members.sort_by(|&a, &b| {
            let a = &reps[a];
            let b = &reps[b];
            b.sig
                .pixels()
                .cmp(&a.sig.pixels())
                .then(b.row.size.cmp(&a.row.size))
                .then(a.row.mtime_ns.cmp(&b.row.mtime_ns))
                .then(a.row.path.cmp(&b.row.path))
        });
        let keeper = &reps[members[0]];
        let copies = members[1..]
            .iter()
            .map(|&m| file_ref(reps[m].row))
            .collect();
        groups.push(Group {
            kind: "similar".into(),
            hash: format!("{:016x}", keeper.sig.dhash),
            keeper: file_ref(keeper.row),
            copies,
            review_only: true,
        });
    }
    groups
}

fn ensure_signatures(
    cat: &mut Catalog,
    rows: &[Row],
    progress: &Progress,
) -> Result<(HashMap<String, Signature>, Vec<PlanError>)> {
    let mut sigs = cat.load_signatures()?;
    let mut missing: BTreeMap<String, &str> = BTreeMap::new();
    for row in rows {
        if !row.hash.is_empty() && !sigs.contains_key(&row.hash) {
            missing.entry(row.hash.clone()).or_insert(row.path.as_str());
        }
    }
    let mut errors = Vec::new();
    progress.set_phase("signatures", missing.len() as u64, "images");
    let computed: Vec<(String, String, Result<Signature>)> = missing
        .into_iter()
        .collect::<Vec<_>>()
        .into_par_iter()
        .map(|(hash, path)| {
            let res = compute(std::path::Path::new(path));
            progress.inc(1);
            (hash, path.to_string(), res)
        })
        .collect();
    let mut stored = Vec::new();
    for (hash, path, res) in computed {
        match res {
            Ok(sig) => {
                stored.push((hash.clone(), sig.clone()));
                sigs.insert(hash, sig);
            }
            Err(e) => errors.push(PlanError::new(
                error_code(&e),
                "signature",
                path,
                format!("{e:#}"),
            )),
        }
    }
    let refs: Vec<(&str, &Signature)> = stored.iter().map(|(h, s)| (h.as_str(), s)).collect();
    cat.put_signatures(&refs)?;
    Ok((sigs, errors))
}

type VideoSigMap = HashMap<String, Vec<VideoFrameSig>>;

fn ensure_video_signatures(
    cat: &mut Catalog,
    rows: &[Row],
    frames_dir: &Path,
    progress: &Progress,
) -> Result<(VideoSigMap, Vec<PlanError>)> {
    let mut sigs = cat.load_video_signatures()?;
    let mut by_hash: BTreeMap<String, &str> = BTreeMap::new();
    for row in rows {
        if !row.hash.is_empty() && !sigs.contains_key(&row.hash) {
            by_hash.entry(row.hash.clone()).or_insert(row.path.as_str());
        }
    }
    let missing: Vec<(String, String)> = by_hash
        .into_iter()
        .map(|(h, p)| (h, p.to_string()))
        .collect();
    let mut errors = Vec::new();
    if missing.is_empty() {
        return Ok((sigs, errors));
    }
    progress.set_phase("video_signatures", missing.len() as u64, "videos");
    let computed: Vec<(String, String, Result<Vec<VideoFrameSig>>)> = missing
        .into_par_iter()
        .map(|(hash, path)| {
            let res = (|| -> Result<Vec<VideoFrameSig>> {
                let p = Path::new(&path);
                let duration = crate::video::duration_secs(p)?;
                let files = crate::video::extract_dedup_frames(p, &hash, frames_dir, duration)?;
                let mut out = Vec::with_capacity(files.len());
                for f in files {
                    let sig = compute(&f.path)?;
                    out.push(VideoFrameSig {
                        frame_idx: f.idx,
                        ts_ms: f.ts_ms,
                        sig,
                    });
                }
                Ok(out)
            })();
            progress.inc(1);
            (hash, path, res)
        })
        .collect();
    let mut good: Vec<(String, Vec<VideoFrameSig>)> = Vec::new();
    for (hash, path, res) in computed {
        match res {
            Ok(frames) => good.push((hash, frames)),
            Err(e) => errors.push(PlanError::new(
                error_code(&e),
                "video_signature",
                path,
                format!("{e:#}"),
            )),
        }
    }
    let refs: Vec<(&str, Vec<VideoFrameSig>)> =
        good.iter().map(|(h, f)| (h.as_str(), f.clone())).collect();
    cat.put_video_signatures(&refs)?;
    for (h, f) in good {
        sigs.insert(h, f);
    }
    Ok((sigs, errors))
}

/// Two videos are near-duplicates when matching keyframes have close dHash,
/// close luma, compatible aspect and compatible sampled timestamp.
pub fn video_confirms(a: &[VideoFrameSig], b: &[VideoFrameSig]) -> bool {
    if a.is_empty() || a.len() != b.len() {
        return false;
    }
    let ta = a.last().map(|f| f.ts_ms).unwrap_or(0) as f64;
    let tb = b.last().map(|f| f.ts_ms).unwrap_or(0) as f64;
    if (ta - tb).abs() > (0.05 * ta.max(tb)).max(200.0) {
        return false;
    }
    for (fa, fb) in a.iter().zip(b.iter()) {
        let ratio = fa.sig.aspect() / fb.sig.aspect();
        if (ratio - 1.0).abs() > video_aspect_tolerance {
            return false;
        }
        if hamming(fa.sig.dhash, fb.sig.dhash) > video_max_bits {
            return false;
        }
        if crate::signature::signature_mad(&fa.sig.luma, &fb.sig.luma) > video_max_mad {
            return false;
        }
    }
    true
}

fn video_groups(
    rows: &[Row],
    sigs: &HashMap<String, Vec<VideoFrameSig>>,
    exact: &[Group],
) -> Vec<Group> {
    let canonical = canonical_map(rows, exact);
    let mut videos: Vec<(&Row, &Vec<VideoFrameSig>)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for row in canonical.values() {
        if row.path.is_empty() || !seen.insert(row.hash.clone()) {
            continue;
        }
        let Some(frames) = sigs.get(&row.hash) else {
            continue;
        };
        if frames.is_empty() || degenerate(frames[0].sig.dhash) {
            continue;
        }
        videos.push((row, frames));
    }
    videos.sort_by(|a, b| a.0.path.cmp(&b.0.path));
    let first_hashes: Vec<u64> = videos.iter().map(|(_, f)| f[0].sig.dhash).collect();
    let pairs = candidate_pairs(&first_hashes, video_max_bits);
    let mut parent: Vec<usize> = (0..videos.len()).collect();
    fn find(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    for &(a, b) in &pairs {
        if !video_confirms(videos[a].1, videos[b].1) {
            continue;
        }
        let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
        if ra != rb {
            parent[ra] = rb;
        }
    }
    let mut comps: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..videos.len() {
        let r = find(&mut parent, i);
        comps.entry(r).or_default().push(i);
    }
    let mut groups = Vec::new();
    for mut members in comps.into_values() {
        if members.len() < 2 {
            continue;
        }
        members.sort_by(|&a, &b| keeper_cmp(videos[a].0, videos[b].0));
        let (keeper_row, keeper_frames) = videos[members[0]];
        let mut copies = Vec::new();
        for &m in &members[1..] {
            if video_confirms(keeper_frames, videos[m].1) {
                copies.push(file_ref(videos[m].0));
            }
        }
        if copies.is_empty() {
            continue;
        }
        groups.push(Group {
            kind: "video".into(),
            hash: keeper_row.hash.clone(),
            keeper: file_ref(keeper_row),
            copies,
            review_only: true,
        });
    }
    groups
}

fn canonical_map<'a>(rows: &'a [Row], exact_groups: &[Group]) -> HashMap<String, &'a Row> {
    let by_path: HashMap<&str, &Row> = rows.iter().map(|r| (r.path.as_str(), r)).collect();
    let mut keeper_by_hash: HashMap<&str, &str> = HashMap::new();
    for g in exact_groups {
        keeper_by_hash.insert(g.hash.as_str(), g.keeper.path.as_str());
    }
    let mut out: HashMap<String, &'a Row> = HashMap::new();
    for row in rows {
        let keeper_path = keeper_by_hash
            .get(row.hash.as_str())
            .copied()
            .unwrap_or(row.path.as_str());
        if let Some(&r) = by_path.get(keeper_path) {
            out.entry(row.hash.clone()).or_insert(r);
        }
    }
    out
}

pub fn plan(
    cat: &mut Catalog,
    kinds: &[String],
    frames_dir: &Path,
    progress: &Progress,
) -> Result<Plan> {
    plan_with_options(cat, kinds, frames_dir, &[], None, progress)
}

pub fn plan_excluding_out(
    cat: &mut Catalog,
    kinds: &[String],
    frames_dir: &Path,
    out: &Path,
    progress: &Progress,
) -> Result<Plan> {
    let out = crate::fsutil::resolve_existing(out);
    plan_with_options(cat, kinds, frames_dir, &[out], None, progress)
}

pub fn plan_with_options(
    cat: &mut Catalog,
    kinds: &[String],
    frames_dir: &Path,
    excludes: &[PathBuf],
    root_filter: Option<&Path>,
    progress: &Progress,
) -> Result<Plan> {
    let excludes: Vec<PathBuf> = excludes
        .iter()
        .map(|p| crate::fsutil::resolve_existing(p))
        .collect();
    let root_filter = root_filter.map(crate::fsutil::resolve_existing);
    plan_inner(
        cat,
        kinds,
        frames_dir,
        &excludes,
        root_filter.as_deref(),
        progress,
    )
}

/// Group precomputed library-relative rows with signatures supplied by the caller.
/// Paths are never resolved against the host filesystem here.
pub fn plan_from_parts(
    kinds: &[String],
    all_rows: Vec<Row>,
    image_rows: Vec<Row>,
    video_rows: Vec<Row>,
    sigs: &HashMap<String, Signature>,
    video_sigs: &HashMap<String, Vec<VideoFrameSig>>,
) -> Result<(Vec<String>, Vec<Group>)> {
    let known = ["exact", "creation", "resized", "similar", "video"];
    let mut wanted: Vec<String> = Vec::new();
    for k in kinds {
        if !known.contains(&k.as_str()) {
            anyhow::bail!(
                "unknown dedup kind {k:?}; expected one of {}",
                known.join(", ")
            );
        }
        if !wanted.contains(k) {
            wanted.push(k.clone());
        }
    }
    if wanted.is_empty() {
        wanted = known.iter().map(|s| s.to_string()).collect();
    }
    wanted.sort_by_key(|k| match k.as_str() {
        "exact" => 0,
        "creation" => 1,
        "resized" => 2,
        "similar" => 3,
        _ => 4,
    });
    let exact = if wanted.iter().any(|k| k == "exact") {
        plan_exact(&all_rows)
    } else {
        Vec::new()
    };
    let canonical = canonical_map(&image_rows, &exact);
    let creation = if wanted.iter().any(|k| k == "creation") {
        creation_groups(&image_rows)
    } else {
        Vec::new()
    };
    let mut edits = HashSet::new();
    for (_, edit) in creation_pairs(&image_rows) {
        edits.insert(edit);
    }
    let need_sigs = wanted.iter().any(|k| k == "resized" || k == "similar");
    let reps = if need_sigs {
        reps(&image_rows, sigs, &edits, &canonical)
    } else {
        Vec::new()
    };
    let resized = if wanted.iter().any(|k| k == "resized") {
        resized_groups(&reps)
    } else {
        Vec::new()
    };
    let similar = if wanted.iter().any(|k| k == "similar") {
        similar_groups(&reps)
    } else {
        Vec::new()
    };
    let video = if wanted.iter().any(|k| k == "video") {
        video_groups(&video_rows, video_sigs, &exact)
    } else {
        Vec::new()
    };
    let mut groups = Vec::new();
    groups.extend(exact);
    groups.extend(creation);
    groups.extend(resized);
    groups.extend(similar);
    groups.extend(video);
    groups.sort_by(|a, b| {
        let rank = |k: &str| match k {
            "exact" => 0,
            "creation" => 1,
            "resized" => 2,
            "similar" => 3,
            _ => 4,
        };
        rank(&a.kind)
            .cmp(&rank(&b.kind))
            .then(a.keeper.path.cmp(&b.keeper.path))
    });
    Ok((wanted, groups))
}

fn plan_inner(
    cat: &mut Catalog,
    kinds: &[String],
    frames_dir: &Path,
    excludes: &[PathBuf],
    root_filter: Option<&Path>,
    progress: &Progress,
) -> Result<Plan> {
    progress.check_cancel()?;
    let known = ["exact", "creation", "resized", "similar", "video"];
    let mut wanted: Vec<String> = Vec::new();
    for k in kinds {
        if !known.contains(&k.as_str()) {
            anyhow::bail!(
                "unknown dedup kind {k:?}; expected one of {}",
                known.join(", ")
            );
        }
        if !wanted.contains(k) {
            wanted.push(k.clone());
        }
    }
    if wanted.is_empty() {
        wanted = known.iter().map(|s| s.to_string()).collect();
    }
    wanted.sort_by_key(|k| match k.as_str() {
        "exact" => 0,
        "creation" => 1,
        "resized" => 2,
        "similar" => 3,
        _ => 4,
    });

    let keep = |rows: Vec<Row>| -> Vec<Row> {
        rows.into_iter()
            .filter(|r| {
                let p = Path::new(&r.path);
                !excludes.iter().any(|out| p.starts_with(out))
                    && root_filter.is_none_or(|root| p.starts_with(root))
            })
            .collect()
    };
    let all_rows = keep(cat.dedup_rows()?);
    let image_rows = keep(cat.image_rows()?);
    let exact = if wanted.iter().any(|k| k == "exact") {
        plan_exact(&all_rows)
    } else {
        Vec::new()
    };
    let canonical = canonical_map(&image_rows, &exact);
    let mut errors = Vec::new();

    let creation = if wanted.iter().any(|k| k == "creation") {
        creation_groups(&image_rows)
    } else {
        Vec::new()
    };
    let mut edits = HashSet::new();
    for (_, edit) in creation_pairs(&image_rows) {
        edits.insert(edit);
    }

    let need_sigs = wanted.iter().any(|k| k == "resized" || k == "similar");
    let (sigs, sig_errors) = if need_sigs {
        ensure_signatures(cat, &image_rows, progress)?
    } else {
        (HashMap::new(), Vec::new())
    };
    progress.check_cancel()?;
    errors.extend(sig_errors);

    let reps = if need_sigs {
        reps(&image_rows, &sigs, &edits, &canonical)
    } else {
        Vec::new()
    };
    let resized = if wanted.iter().any(|k| k == "resized") {
        resized_groups(&reps)
    } else {
        Vec::new()
    };
    let similar = if wanted.iter().any(|k| k == "similar") {
        similar_groups(&reps)
    } else {
        Vec::new()
    };
    let video = if wanted.iter().any(|k| k == "video") {
        let video_rows = keep(cat.video_rows()?);
        let (video_sigs, video_errors) =
            ensure_video_signatures(cat, &video_rows, frames_dir, progress)?;
        progress.check_cancel()?;
        errors.extend(video_errors);
        video_groups(&video_rows, &video_sigs, &exact)
    } else {
        Vec::new()
    };

    let mut groups = Vec::new();
    groups.extend(exact);
    groups.extend(creation);
    groups.extend(resized);
    groups.extend(similar);
    groups.extend(video);
    // stable deterministic ordering within kinds: kind order then keeper path
    groups.sort_by(|a, b| {
        let rank = |k: &str| match k {
            "exact" => 0,
            "creation" => 1,
            "resized" => 2,
            "similar" => 3,
            _ => 4,
        };
        rank(&a.kind)
            .cmp(&rank(&b.kind))
            .then(a.keeper.path.cmp(&b.keeper.path))
    });

    let roots = cat.roots()?.into_iter().map(|(_, p)| p).collect();
    let mut plan = Plan {
        kinds: wanted,
        groups,
        errors,
        ..Default::default()
    };
    plan.seal(roots);
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(path: &str, hash: &str, size: i64, mtime: i64) -> Row {
        Row {
            path: path.into(),
            hash: hash.into(),
            size,
            mtime_ns: mtime,
        }
    }

    fn sig(dhash: u64, w: u32, h: u32, luma: Vec<u8>) -> Signature {
        Signature {
            dhash,
            width: w,
            height: h,
            luma,
        }
    }

    #[test]
    fn groups_exact_by_hash_with_keeper_order() {
        let rows = vec![
            row("/b.jpg", "h1", 10, 5),
            row("/a.jpg", "h1", 10, 5),
            row("/c.jpg", "h1", 20, 9),
            row("/d.jpg", "h1", 10, 1),
            row("/u.jpg", "h2", 7, 1),
        ];
        let groups = plan_exact(&rows);
        assert_eq!(groups.len(), 1);
        let g = &groups[0];
        assert_eq!(g.keeper.path, "/c.jpg");
        let copy_paths: Vec<&str> = g.copies.iter().map(|c| c.path.as_str()).collect();
        assert_eq!(copy_paths, vec!["/d.jpg", "/a.jpg", "/b.jpg"]);
    }

    #[test]
    fn only_exact_kind_may_act_without_review() {
        assert!(can_auto_act("exact"));
        for kind in ["creation", "resized", "similar", "video"] {
            assert!(!can_auto_act(kind), "{kind} must require per-copy approval");
        }
    }

    #[test]
    fn ignores_unique_and_empty_hashes() {
        let rows = vec![row("/a.jpg", "", 5, 1), row("/b.jpg", "", 5, 1)];
        assert!(plan_exact(&rows).is_empty());
    }

    #[test]
    fn takeout_creation_names() {
        assert!(original_names("a-edited.jpg").contains(&"a.jpg".to_string()));
        assert!(original_names("a-edited.jpg").contains(&"a.JPG".to_string()));
        assert!(original_names("a-EFFECTS(1).jpg").contains(&"a(1).jpg".to_string()));
        assert!(original_names("a-SMILE.JPG").contains(&"a.jpg".to_string()));
        assert!(original_names("a.jpg").is_empty());
        assert_eq!(split_counter("x(12)"), ("x", "(12)"));
        assert_eq!(split_counter("x()"), ("x()", ""));
    }

    #[test]
    fn resized_requires_different_size_and_close_pixels() {
        let luma = vec![100u8; 64 * 64];
        let a = sig(0x1234, 800, 600, luma.clone());
        let b = sig(0x1235, 1600, 1200, luma.clone());
        let c = sig(0x1235, 1600, 1200, luma.clone());
        assert!(confirms(&a, &b));
        assert!(!confirms(&b, &c));
        let diff = vec![200u8; 64 * 64];
        let d = sig(0x1235, 1600, 1200, diff);
        assert!(!confirms(&a, &d));
    }

    #[test]
    fn similar_keeper_prefers_resolution_then_size_then_older_mtime_then_path() {
        let base = 0xaaaa_aaaa_aaaa_aaaau64;
        let luma = vec![100u8; 64 * 64];
        let rows = [
            row("/low.jpg", "h1", 9999, 0),
            row("/big-new.jpg", "h2", 200, 10),
            row("/big-old.jpg", "h3", 200, 5),
            row("/big-old2.jpg", "h4", 200, 5),
        ];
        let sigs = [
            sig(base ^ 1, 800, 600, luma.clone()),
            sig(base ^ 2, 1600, 1200, luma.clone()),
            sig(base ^ 3, 1600, 1200, luma.clone()),
            sig(base ^ 4, 1600, 1200, luma),
        ];
        let reps: Vec<Rep<'_>> = rows
            .iter()
            .zip(sigs.iter())
            .map(|(row, sig)| Rep { row, sig })
            .collect();
        let groups = similar_groups(&reps);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].keeper.path, "/big-old.jpg");
    }

    #[test]
    fn candidate_search_supports_threshold_eight() {
        let hashes = [
            0x0102_0304_0506_0708u64,
            0x0102_0304_0506_0709u64,
            0xffff_ffff_ffff_ffff,
        ];
        let pairs = candidate_pairs(&hashes, 8);
        assert!(pairs.contains(&(0, 1)));
        assert!(!pairs.contains(&(0, 2)));
    }

    #[test]
    fn candidate_search_finds_close_hash() {
        let hashes = [0b0000u64, 0b0001u64, 0xffff_ffff_ffff_ffffu64];
        let pairs = candidate_pairs(&hashes, 4);
        assert!(pairs.contains(&(0, 1)));
        assert!(!pairs.contains(&(0, 2)));
    }

    #[test]
    fn resized_group_verifies_against_keeper() {
        let rows = [
            row("/small.jpg", "h1", 100, 2),
            row("/big.jpg", "h2", 200, 1),
        ];
        let luma = vec![100u8; 64 * 64];
        let sigs = HashMap::from([
            ("h1".to_string(), sig(0xaaaa, 800, 600, luma.clone())),
            ("h2".to_string(), sig(0xaaab, 1600, 1200, luma)),
        ]);
        let canonical: HashMap<String, &Row> = rows.iter().map(|r| (r.hash.clone(), r)).collect();
        let reps = reps(&rows, &sigs, &HashSet::new(), &canonical);
        let groups = resized_groups(&reps);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].keeper.path, "/big.jpg");
        assert_eq!(groups[0].copies[0].path, "/small.jpg");
        assert!(groups[0].review_only);
    }

    fn video_sig(dhash: u64, w: u32, h: u32, luma: u8, ts_ms: i64) -> VideoFrameSig {
        VideoFrameSig {
            frame_idx: 0,
            ts_ms,
            sig: Signature {
                dhash,
                width: w,
                height: h,
                luma: vec![luma; 64 * 64],
            },
        }
    }

    #[test]
    fn video_confirms_reencoded_keyframes_and_rejects_changes() {
        let a = vec![video_sig(0xaa00, 256, 144, 100, 1000)];
        let b = vec![video_sig(0xaa03, 256, 144, 102, 1000)];
        assert!(video_confirms(&a, &b));
        // aspect mismatch
        assert!(!video_confirms(
            &a,
            &[video_sig(0xaa00, 256, 192, 100, 1000)]
        ));
        // luma too different
        assert!(!video_confirms(
            &a,
            &[video_sig(0xaa00, 256, 144, 130, 1000)]
        ));
        // duration too different
        assert!(!video_confirms(
            &a,
            &[video_sig(0xaa00, 256, 144, 100, 1500)]
        ));
        // different keyframe count
        assert!(!video_confirms(&a, &[]));
    }

    #[test]
    fn video_groups_reencoded_pair_and_keeps_larger_file() {
        let rows = vec![
            row("/v/orig.mp4", "hv1", 500, 2),
            row("/v/reenc.mp4", "hv2", 100, 2),
            row("/v/other.mp4", "hv3", 100, 2),
        ];
        let mut sigs: HashMap<String, Vec<VideoFrameSig>> = HashMap::new();
        sigs.insert(
            "hv1".into(),
            vec![video_sig(0xaaaa_aaaa_aaaa_aaaa, 256, 144, 100, 1000)],
        );
        sigs.insert(
            "hv2".into(),
            vec![video_sig(0xaaaa_aaaa_aaaa_aaab, 256, 144, 101, 1000)],
        );
        sigs.insert(
            "hv3".into(),
            vec![video_sig(0x5555_5555_5555_5555, 256, 144, 200, 1000)],
        );
        let groups = video_groups(&rows, &sigs, &[]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].kind, "video");
        assert_eq!(groups[0].keeper.path, "/v/orig.mp4");
        assert_eq!(groups[0].copies[0].path, "/v/reenc.mp4");
        assert!(groups[0].review_only);
    }

    #[test]
    fn creation_groups_pair_edit_and_mark_review_only() {
        let p = |parts: &[&str]| {
            let mut b = if cfg!(windows) {
                std::path::PathBuf::from(r"C:\p")
            } else {
                std::path::PathBuf::from("/p")
            };
            for part in parts {
                b.push(part);
            }
            b.to_string_lossy().into_owned()
        };
        let (a, a_edit, b) = (p(&["a.jpg"]), p(&["a-edited.jpg"]), p(&["b.jpg"]));
        let rows = [
            row(&a, "h1", 100, 2),
            row(&a_edit, "h2", 90, 2),
            row(&b, "h3", 100, 2),
        ];
        let groups = creation_groups(&rows);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].keeper.path, a);
        assert_eq!(groups[0].copies[0].path, a_edit);
        assert!(groups[0].review_only);
        let edits: HashSet<String> = creation_pairs(&rows).into_iter().map(|(_, e)| e).collect();
        assert!(edits.contains(&a_edit));
    }
}
