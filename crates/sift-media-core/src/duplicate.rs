//! Library-relative duplicate plans, review decisions, and clean plans.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::canonical::blake3_digest;
use crate::date_plan::{SourceFile, collect_sources_with_cache};
use crate::error::{ErrorCode, coded};
use crate::fsutil;
use crate::library::Library;
use crate::library_scan::{index_exists, scan_library, seed_index_cache};
use crate::paths::{RelPath, ensure_no_symlink, is_protected};
use crate::plan::{
    CleanItem, CleanPlanBody, DedupFileRef, DedupGroup, DedupPlanBody, PlanFile, PlanKind,
    load_stored_plan, store_new_plan,
};
use crate::portable_trash;
use crate::review::DecisionState;

pub const REVIEW_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionEntry {
    pub path: RelPath,
    pub state: DecisionState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewFile {
    pub schema_version: u32,
    pub library_id: String,
    pub dedup_plan_id: String,
    pub dedup_plan_digest: String,
    pub decisions: Vec<DecisionEntry>,
    pub digest: String,
}

#[derive(Serialize)]
struct SignedReview<'a> {
    schema_version: u32,
    library_id: &'a str,
    dedup_plan_id: &'a str,
    dedup_plan_digest: &'a str,
    decisions: &'a [DecisionEntry],
}

impl ReviewFile {
    fn signed_digest(&self) -> Result<String> {
        blake3_digest(
            "sift.review.v1",
            &SignedReview {
                schema_version: self.schema_version,
                library_id: &self.library_id,
                dedup_plan_id: &self.dedup_plan_id,
                dedup_plan_digest: &self.dedup_plan_digest,
                decisions: &self.decisions,
            },
        )
    }

    fn seal(&mut self) -> Result<()> {
        self.decisions.sort_by(|a, b| a.path.cmp(&b.path));
        self.digest = self.signed_digest()?;
        Ok(())
    }

    fn validate(&self, library: &Library, plan: &PlanFile, body: &DedupPlanBody) -> Result<()> {
        if self.schema_version != REVIEW_SCHEMA_VERSION {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!("unsupported review schema {}", self.schema_version)
            ));
        }
        if self.library_id != library.meta().library_id
            || self.dedup_plan_id != plan.plan_id
            || self.dedup_plan_digest != plan.digest
        {
            bail!(coded(
                ErrorCode::SourceChanged,
                "review decisions do not belong to this duplicate plan"
            ));
        }
        let copies = copy_paths(body);
        let keepers = keeper_paths(body);
        let mut seen = HashSet::new();
        for decision in &self.decisions {
            if !seen.insert(decision.path.clone()) {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    "review file has duplicate path decisions"
                ));
            }
            if !copies.contains(&decision.path) && !keepers.contains(&decision.path) {
                bail!(coded(
                    ErrorCode::SourceChanged,
                    format!(
                        "review path is not in the duplicate plan: {}",
                        decision.path
                    )
                ));
            }
            if keepers.contains(&decision.path) && decision.state == DecisionState::Remove {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    format!(
                        "review decision tries to remove a keeper: {}",
                        decision.path
                    )
                ));
            }
        }
        if self.signed_digest()? != self.digest {
            bail!(coded(
                ErrorCode::SourceChanged,
                "review file digest mismatch; decisions are stale or damaged"
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopyDecisionView {
    pub path: RelPath,
    pub hash: String,
    pub size: u64,
    pub mtime_ns: i64,
    pub state: DecisionState,
    pub effective: DecisionState,
    pub protected_keeper: bool,
    pub review_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewGroupView {
    pub group_id: String,
    pub kind: String,
    pub review_only: bool,
    pub keeper: DedupFileRef,
    pub copies: Vec<CopyDecisionView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanReport {
    pub operation_id: String,
    pub plan_id: String,
    pub state: String,
    pub moved: u64,
    pub failed: u64,
    pub bytes: u64,
    pub errors: Vec<String>,
}

fn mtime_ns(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

fn group_id(kind: &str, keeper: &RelPath, copies: &[DedupFileRef]) -> String {
    let mut h = blake3::Hasher::new();
    h.update(kind.as_bytes());
    h.update(b"\n");
    h.update(keeper.as_str().as_bytes());
    h.update(b"\n");
    for c in copies {
        h.update(c.path.as_str().as_bytes());
        h.update(b"\n");
    }
    let hex = h.finalize().to_hex();
    format!("g-{}", &hex[..12])
}

fn keeper_cmp(a: &SourceFile, b: &SourceFile) -> std::cmp::Ordering {
    b.size
        .cmp(&a.size)
        .then(a.mtime_ns.cmp(&b.mtime_ns))
        .then(a.rel.cmp(&b.rel))
}

fn file_ref(file: &SourceFile) -> Result<DedupFileRef> {
    Ok(DedupFileRef {
        path: file.rel.clone(),
        size: file.size,
        mtime_ns: file.mtime_ns,
        hash: file.hash.clone(),
    })
}

/// Scan the library, group exact duplicates, seal the plan, and store it under
/// `Sift/.sift/plans/`. Never moves media.
pub fn create_dedup_plan(
    library: &Library,
    cache_dir: &Path,
    kinds: &[String],
) -> Result<PlanFile> {
    if kinds.iter().any(|kind| kind != "exact" && kind != "all") {
        bail!(coded(
            ErrorCode::InvalidInput,
            "only exact duplicate detection is supported"
        ));
    }
    if !index_exists(library, cache_dir) {
        scan_library(library, cache_dir)?;
    }
    seed_index_cache(library, cache_dir);
    let sources = collect_sources_with_cache(library, cache_dir)?;
    let mut by_hash: HashMap<&str, Vec<&SourceFile>> = HashMap::new();
    for source in &sources {
        if !source.hash.is_empty() {
            by_hash
                .entry(source.hash.as_str())
                .or_default()
                .push(source);
        }
    }
    let mut converted = Vec::new();
    let mut warnings = Vec::new();
    for (hash, mut files) in by_hash {
        if files.len() < 2 {
            continue;
        }
        files.sort_by(|a, b| keeper_cmp(a, b));
        let keeper = file_ref(files[0])?;
        let mut copies = Vec::new();
        for file in &files[1..] {
            copies.push(file_ref(file)?);
        }
        let gid = group_id("exact", &keeper.path, &copies);
        converted.push(DedupGroup {
            group_id: gid,
            kind: "exact".to_string(),
            hash: hash.to_string(),
            keeper,
            copies,
            review_only: false,
        });
    }
    converted.sort_by(|a, b| a.group_id.cmp(&b.group_id));
    let _ = &mut warnings;
    let files_in_groups = converted.iter().map(|g| 1 + g.copies.len()).sum();
    let copies = converted.iter().map(|g| g.copies.len()).sum();
    let bytes_reclaimable = converted
        .iter()
        .flat_map(|g| g.copies.iter())
        .map(|c| c.size)
        .sum();
    let body = DedupPlanBody {
        policy_version: 1,
        algorithm_version: 1,
        kinds: vec!["exact".to_string()],
        scan_roots: vec![".".to_string()],
        files_in_groups,
        copies,
        bytes_reclaimable,
        groups: converted,
    };
    let revision = library.read_revision()?;
    let plan = PlanFile::new_dedup(&library.meta().library_id, revision, body, warnings)?;
    store_new_plan(library, &plan)?;
    Ok(plan)
}

fn load_dedup(library: &Library, plan_id: &str) -> Result<(PlanFile, DedupPlanBody)> {
    let plan = load_stored_plan(library, plan_id)?;
    if plan.kind != PlanKind::Dedup {
        bail!(coded(
            ErrorCode::InvalidInput,
            format!("plan {plan_id} is not a duplicate plan")
        ));
    }
    let body = plan
        .dedup
        .clone()
        .ok_or_else(|| coded(ErrorCode::InvalidInput, "dedup plan is missing body"))?;
    Ok((plan, body))
}

fn keeper_paths(body: &DedupPlanBody) -> HashSet<RelPath> {
    body.groups.iter().map(|g| g.keeper.path.clone()).collect()
}

fn copy_paths(body: &DedupPlanBody) -> HashSet<RelPath> {
    body.groups
        .iter()
        .flat_map(|g| g.copies.iter().map(|c| c.path.clone()))
        .collect()
}

fn exact_copy_paths(body: &DedupPlanBody) -> HashSet<RelPath> {
    body.groups
        .iter()
        .filter(|g| g.kind == "exact")
        .flat_map(|g| g.copies.iter().map(|c| c.path.clone()))
        .collect()
}

pub(crate) fn effective_state(
    body: &DedupPlanBody,
    states: &HashMap<RelPath, DecisionState>,
    path: &RelPath,
) -> DecisionState {
    if keeper_paths(body).contains(path) {
        return DecisionState::Keep;
    }
    let mut explicit: Option<DecisionState> = None;
    let mut appears = false;
    for group in &body.groups {
        if group.copies.iter().any(|c| &c.path == path) {
            appears = true;
            if let Some(state) = states.get(path) {
                explicit = Some(match (explicit, *state) {
                    (Some(DecisionState::Keep), _) | (_, DecisionState::Keep) => {
                        DecisionState::Keep
                    }
                    (Some(DecisionState::Remove), _) | (_, DecisionState::Remove) => {
                        DecisionState::Remove
                    }
                    _ => DecisionState::Undecided,
                });
            }
        }
    }
    if !appears {
        return DecisionState::Keep;
    }
    match explicit {
        Some(DecisionState::Keep) => DecisionState::Keep,
        Some(DecisionState::Remove) => DecisionState::Remove,
        _ => {
            if exact_copy_paths(body).contains(path) {
                DecisionState::Remove
            } else {
                DecisionState::Keep
            }
        }
    }
}

pub(crate) fn verify_dedup_sources(library: &Library, body: &DedupPlanBody) -> Result<()> {
    let mut seen = HashSet::new();
    for group in &body.groups {
        for file in std::iter::once(&group.keeper).chain(group.copies.iter()) {
            if !seen.insert(file.path.clone()) {
                continue;
            }
            if is_protected(&file.path) {
                bail!(coded(
                    ErrorCode::SourceChanged,
                    format!("dedup file is protected: {}", file.path)
                ));
            }
            ensure_no_symlink(library.root(), &file.path)?;
            let abs = library.to_absolute(&file.path);
            let meta = fs::symlink_metadata(&abs).map_err(|_| {
                coded(
                    ErrorCode::SourceMissing,
                    format!("duplicate source is missing: {}", file.path),
                )
            })?;
            if meta.file_type().is_symlink() || !meta.file_type().is_file() {
                bail!(coded(
                    ErrorCode::SourceChanged,
                    format!("duplicate source is not a regular file: {}", file.path)
                ));
            }
            if meta.len() != file.size || mtime_ns(&meta) != file.mtime_ns {
                bail!(coded(
                    ErrorCode::SourceChanged,
                    format!("duplicate source metadata changed: {}", file.path)
                ));
            }
            let actual = format!("blake3:{}", crate::scan::hash_file(&abs)?);
            if actual != file.hash {
                bail!(coded(
                    ErrorCode::SourceChanged,
                    format!("duplicate source content changed: {}", file.path)
                ));
            }
        }
    }
    Ok(())
}

fn build_review_file(
    library: &Library,
    plan: &PlanFile,
    states: &HashMap<RelPath, DecisionState>,
) -> Result<ReviewFile> {
    let mut decisions: Vec<DecisionEntry> = states
        .iter()
        .map(|(path, state)| DecisionEntry {
            path: path.clone(),
            state: *state,
        })
        .collect();
    decisions.sort_by(|a, b| a.path.cmp(&b.path));
    let mut file = ReviewFile {
        schema_version: REVIEW_SCHEMA_VERSION,
        library_id: library.meta().library_id.clone(),
        dedup_plan_id: plan.plan_id.clone(),
        dedup_plan_digest: plan.digest.clone(),
        decisions,
        digest: String::new(),
    };
    file.seal()?;
    Ok(file)
}

fn load_review(
    library: &Library,
    plan: &PlanFile,
    body: &DedupPlanBody,
) -> Result<(HashMap<RelPath, DecisionState>, ReviewFile)> {
    let path = library.review_path(&plan.digest)?;
    if path.is_file() {
        let text = fs::read_to_string(&path)
            .with_context(|| format!("read review file {}", path.display()))?;
        let file: ReviewFile = serde_json::from_str(&text)
            .with_context(|| format!("parse review file {}", path.display()))?;
        file.validate(library, plan, body)?;
        let states = file
            .decisions
            .iter()
            .map(|d| (d.path.clone(), d.state))
            .collect();
        return Ok((states, file));
    }
    let file = build_review_file(library, plan, &HashMap::new())?;
    Ok((HashMap::new(), file))
}

fn write_review(library: &Library, file: &ReviewFile) -> Result<()> {
    let mut clean = file.clone();
    clean.seal()?;
    let path = library.review_path(&clean.dedup_plan_digest)?;
    fsutil::create_dir_synced(&library.review_dir())?;
    let bytes = format!("{}\n", serde_json::to_string_pretty(&clean)?);
    fsutil::atomic_write(&path, bytes.as_bytes())
}

pub(crate) fn review_snapshot(
    library: &Library,
    dedup_plan_id: &str,
) -> Result<(
    PlanFile,
    DedupPlanBody,
    HashMap<RelPath, DecisionState>,
    String,
)> {
    let (plan, body) = load_dedup(library, dedup_plan_id)?;
    let (states, file) = load_review(library, &plan, &body)?;
    Ok((plan, body, states, file.digest))
}

pub fn list_review_groups(library: &Library, dedup_plan_id: &str) -> Result<Vec<ReviewGroupView>> {
    let (_plan, body) = load_dedup(library, dedup_plan_id)?;
    let (states, _) = load_review(library, &_plan, &body)?;
    let keepers = keeper_paths(&body);
    let mut out = Vec::with_capacity(body.groups.len());
    for group in &body.groups {
        let review_only = false;
        let copies = group
            .copies
            .iter()
            .map(|copy| {
                let protected = keepers.contains(&copy.path);
                let explicit = states
                    .get(&copy.path)
                    .copied()
                    .unwrap_or(DecisionState::Undecided);
                CopyDecisionView {
                    path: copy.path.clone(),
                    hash: copy.hash.clone(),
                    size: copy.size,
                    mtime_ns: copy.mtime_ns,
                    state: if protected {
                        DecisionState::Keep
                    } else {
                        explicit
                    },
                    effective: effective_state(&body, &states, &copy.path),
                    protected_keeper: protected,
                    review_only,
                }
            })
            .collect();
        out.push(ReviewGroupView {
            group_id: group.group_id.clone(),
            kind: group.kind.clone(),
            review_only,
            keeper: group.keeper.clone(),
            copies,
        });
    }
    Ok(out)
}

pub fn update_review_decisions(
    library: &Library,
    dedup_plan_id: &str,
    updates: &[(RelPath, DecisionState)],
) -> Result<Vec<ReviewGroupView>> {
    let (plan, body) = load_dedup(library, dedup_plan_id)?;
    verify_dedup_sources(library, &body)?;
    let (mut states, _file) = load_review(library, &plan, &body)?;
    let keepers = keeper_paths(&body);
    let copies = copy_paths(&body);
    let before = states.clone();
    for (path, state) in updates {
        if !copies.contains(path) && !keepers.contains(path) {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!("path is not in this duplicate plan: {path}")
            ));
        }
        if keepers.contains(path) && *state == DecisionState::Remove {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!("keeper is protected and cannot be removed: {path}")
            ));
        }
        states.insert(path.clone(), *state);
    }
    if states != before {
        let file = build_review_file(library, &plan, &states)?;
        write_review(library, &file)?;
        let next = library.read_revision()? + 1;
        library.write_revision(next)?;
    }
    list_review_groups(library, dedup_plan_id)
}

/// Seal a clean plan from the current review decisions. No media or sidecar changes.
pub fn build_clean_body(library: &Library, dedup_plan_id: &str) -> Result<CleanPlanBody> {
    let (dedup_plan, body, states, review_digest) = review_snapshot(library, dedup_plan_id)?;
    verify_dedup_sources(library, &body)?;
    let keepers_set = keeper_paths(&body);
    let mut keepers: Vec<RelPath> = keepers_set.iter().cloned().collect();
    keepers.sort();
    let mut selected: BTreeMap<RelPath, CleanItem> = BTreeMap::new();
    for group in &body.groups {
        for copy in &group.copies {
            if keepers_set.contains(&copy.path) {
                continue;
            }
            if effective_state(&body, &states, &copy.path) != DecisionState::Remove {
                continue;
            }
            if selected.contains_key(&copy.path) {
                continue;
            }
            let trash_id = format!("tr-{}", uuid::Uuid::new_v4().simple());
            let trash_path = portable_trash::trash_rel_path(&trash_id, copy.path.file_name())?;
            portable_trash::ensure_absent_casefold(library, &trash_path)?;
            if portable_trash::sidecar_path(library, &trash_id)?.exists() {
                bail!(coded(
                    ErrorCode::Conflict,
                    format!("trash sidecar already exists for {trash_id}")
                ));
            }
            selected.insert(
                copy.path.clone(),
                CleanItem {
                    item_id: crate::plan::item_id(
                        &library.meta().library_id,
                        &copy.path,
                        &copy.hash,
                    ),
                    group_id: group.group_id.clone(),
                    group_kind: group.kind.clone(),
                    source: copy.path.clone(),
                    content_hash: copy.hash.clone(),
                    size: copy.size,
                    mtime_ns: copy.mtime_ns,
                    keeper: group.keeper.path.clone(),
                    keeper_hash: group.keeper.hash.clone(),
                    keeper_size: group.keeper.size,
                    keeper_mtime_ns: group.keeper.mtime_ns,
                    trash_id,
                    trash_path,
                },
            );
        }
    }
    let items: Vec<CleanItem> = selected.into_values().collect();
    let count = items.len();
    let bytes = items.iter().map(|i| i.size).sum();
    Ok(CleanPlanBody {
        dedup_plan_id: dedup_plan.plan_id.clone(),
        dedup_plan_digest: dedup_plan.digest.clone(),
        review_digest,
        keepers,
        items,
        count,
        bytes,
    })
}

pub fn create_clean_plan(library: &Library, dedup_plan_id: &str) -> Result<PlanFile> {
    let clean_body = build_clean_body(library, dedup_plan_id)?;
    let revision = library.read_revision()?;
    let plan = PlanFile::new_clean(&library.meta().library_id, revision, clean_body, Vec::new())?;
    store_new_plan(library, &plan)?;
    Ok(plan)
}

/// Attach exact-duplicate cleanup to an existing sorting plan. Copies that are
/// part of the sorting plan are excluded from moves; duplicates outside the
/// plan are never touched.
pub fn attach_exact_duplicates(
    library: &Library,
    cache_dir: &Path,
    plan: &mut PlanFile,
) -> Result<()> {
    if plan.kind != crate::plan::PlanKind::Sort || plan.clean.is_some() {
        return Ok(());
    }
    let copy_paths: HashSet<RelPath> = plan
        .items
        .iter()
        .filter(|item| {
            matches!(
                item.action,
                crate::plan::PlanAction::Move | crate::plan::PlanAction::InPlace
            )
        })
        .map(|item| item.source.clone())
        .collect();
    let dedup_plan = create_dedup_plan(library, cache_dir, &["exact".to_string()])?;
    let mut clean = build_clean_body(library, &dedup_plan.plan_id)?;
    clean.items.retain(|item| copy_paths.contains(&item.source));
    let removed: HashSet<RelPath> = clean.items.iter().map(|item| item.source.clone()).collect();
    if removed.is_empty() {
        return Ok(());
    }
    // The keeper must survive either as a planned move or because it is not
    // part of this plan. Never clean copies when no keeper exists.
    let keeper_exists = clean
        .items
        .iter()
        .all(|item| library.to_absolute(&item.keeper).is_file());
    if !keeper_exists {
        return Ok(());
    }
    for item in &mut plan.items {
        if removed.contains(&item.source) && item.action == crate::plan::PlanAction::Move {
            item.action = crate::plan::PlanAction::Exclude;
            item.reason = "duplicate.cleanup".to_string();
        }
    }
    clean.count = clean.items.len();
    clean.bytes = clean.items.iter().map(|item| item.size).sum();
    plan.clean = Some(clean);
    plan.seal()?;
    Ok(())
}
