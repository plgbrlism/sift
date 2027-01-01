//! Clean apply, portable trash restore/empty, and crash reconciliation.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::time::UNIX_EPOCH;

use crate::duplicate;
use crate::error::{ErrorCode, ErrorRecord, coded, error_code};
use crate::fsutil;
use crate::journal::{
    EntryRecord, OperationRecord, append_entry, append_operation, read_entries, read_operations,
};
use crate::library::{Library, now_rfc3339};
use crate::paths::{RelPath, ensure_no_symlink, is_protected};
use crate::plan::{
    CleanItem, PlanAction, PlanFile, PlanKind, PlanStatus, RestoreItem, RestorePlanBody, item_id,
    load_stored_plan, replace_plan, store_new_plan,
};
use crate::plan_apply::ApplyReport;
use crate::portable_trash::{self, TrashSidecar, TrashState};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmptyPreview {
    pub items: usize,
    pub bytes: u64,
    pub trash_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmptyReport {
    pub operation_id: String,
    pub state: String,
    pub deleted: u64,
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

fn entry(
    op_id: &str,
    kind: &str,
    phase: &str,
    item_id: &str,
    src: Option<&str>,
    dst: Option<&str>,
    hash: Option<&str>,
    status: Option<&str>,
    error: Option<&str>,
) -> Result<EntryRecord> {
    Ok(EntryRecord {
        seq: 0,
        op_id: op_id.to_string(),
        kind: kind.to_string(),
        phase: phase.to_string(),
        item_id: item_id.to_string(),
        path_scope: "library".to_string(),
        src: src.map(str::to_string),
        dst: dst.map(str::to_string),
        hash: hash.map(str::to_string),
        status: status.map(str::to_string),
        error: error.map(str::to_string),
        ts: now_rfc3339()?,
        checksum: String::new(),
    })
}

#[allow(clippy::too_many_arguments)]
fn op_record(
    op_id: &str,
    record: &str,
    kind: &str,
    plan_id: &str,
    plan_digest: &str,
    state: &str,
    revision: u64,
    started: &str,
    finished: Option<String>,
    counts: BTreeMap<String, u64>,
) -> OperationRecord {
    OperationRecord {
        seq: 0,
        op_id: op_id.to_string(),
        record: record.to_string(),
        kind: kind.to_string(),
        mode: None,
        plan_id: plan_id.to_string(),
        plan_digest: plan_digest.to_string(),
        state: state.to_string(),
        revision,
        started: started.to_string(),
        finished,
        counts,
        checksum: String::new(),
    }
}

fn set_plan_status(
    library: &Library,
    plan: &PlanFile,
    status: PlanStatus,
    operation_id: Option<&str>,
) -> Result<()> {
    let mut updated = plan.clone();
    updated.status = status;
    updated.operation_id = operation_id.map(str::to_string);
    replace_plan(library, &updated)
}

fn verify_file_facts(
    library: &Library,
    rel: &RelPath,
    size: u64,
    mtime: i64,
    hash: &str,
    stage: &str,
) -> Result<()> {
    ensure_no_symlink(library.root(), rel)?;
    let abs = library.to_absolute(rel);
    let meta = fs::symlink_metadata(&abs).map_err(|_| {
        coded(
            ErrorCode::SourceMissing,
            format!("{stage} is missing: {rel}"),
        )
    })?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        bail!(coded(
            ErrorCode::SourceChanged,
            format!("{stage} is not a regular file: {rel}")
        ));
    }
    if meta.len() != size || mtime_ns(&meta) != mtime {
        bail!(coded(
            ErrorCode::SourceChanged,
            format!("{stage} metadata changed: {rel}")
        ));
    }
    let actual = format!("blake3:{}", crate::scan::hash_file(&abs)?);
    if actual != hash {
        bail!(coded(
            ErrorCode::SourceChanged,
            format!("{stage} content changed: {rel}")
        ));
    }
    Ok(())
}

pub(crate) fn clean_preflight(library: &Library, plan: &PlanFile) -> Result<()> {
    let clean = plan
        .clean
        .as_ref()
        .ok_or_else(|| coded(ErrorCode::InvalidInput, "clean plan is missing body"))?;
    if plan.base_revision != library.read_revision()? {
        bail!(coded(
            ErrorCode::SourceChanged,
            "clean plan is stale: library revision changed"
        ));
    }
    let (dedup_plan, body, states, review_digest) =
        duplicate::review_snapshot(library, &clean.dedup_plan_id)?;
    if dedup_plan.digest != clean.dedup_plan_digest {
        bail!(coded(
            ErrorCode::SourceChanged,
            "clean plan duplicate reference changed"
        ));
    }
    if review_digest != clean.review_digest {
        bail!(coded(
            ErrorCode::SourceChanged,
            "review decisions changed since the clean plan was sealed"
        ));
    }
    duplicate::verify_dedup_sources(library, &body)?;
    let mut dedup_keepers: Vec<RelPath> =
        body.groups.iter().map(|g| g.keeper.path.clone()).collect();
    dedup_keepers.sort();
    if dedup_keepers != clean.keepers {
        bail!(coded(
            ErrorCode::SourceChanged,
            "clean plan keeper set does not match the duplicate plan"
        ));
    }
    for item in &clean.items {
        let group = body
            .groups
            .iter()
            .find(|g| g.group_id == item.group_id)
            .ok_or_else(|| coded(ErrorCode::SourceChanged, "clean group is missing"))?;
        if group.kind != item.group_kind || group.keeper.path != item.keeper {
            bail!(coded(
                ErrorCode::SourceChanged,
                "clean item keeper or group changed"
            ));
        }
        if group.keeper.hash != item.keeper_hash
            || group.keeper.size != item.keeper_size
            || group.keeper.mtime_ns != item.keeper_mtime_ns
        {
            bail!(coded(
                ErrorCode::SourceChanged,
                "clean item keeper facts do not match duplicate plan"
            ));
        }
        let copy = group
            .copies
            .iter()
            .find(|c| c.path == item.source)
            .ok_or_else(|| {
                coded(
                    ErrorCode::SourceChanged,
                    format!("clean source is not a copy in its group: {}", item.source),
                )
            })?;
        if copy.hash != item.content_hash
            || copy.size != item.size
            || copy.mtime_ns != item.mtime_ns
        {
            bail!(coded(
                ErrorCode::SourceChanged,
                format!(
                    "clean item facts do not match duplicate plan: {}",
                    item.source
                )
            ));
        }
        if clean.keepers.contains(&item.source) || item.source == item.keeper {
            bail!(coded(
                ErrorCode::Conflict,
                format!("clean plan tries to move a keeper: {}", item.source)
            ));
        }
        if duplicate::effective_state(&body, &states, &item.source)
            != crate::review::DecisionState::Remove
        {
            bail!(coded(
                ErrorCode::SourceChanged,
                format!("clean item is not approved for removal: {}", item.source)
            ));
        }
        if is_protected(&item.source) || is_protected(&item.keeper) {
            bail!(coded(
                ErrorCode::Conflict,
                "clean item references a protected path"
            ));
        }
        verify_file_facts(
            library,
            &item.source,
            item.size,
            item.mtime_ns,
            &item.content_hash,
            "clean copy",
        )?;
        verify_file_facts(
            library,
            &item.keeper,
            item.keeper_size,
            item.keeper_mtime_ns,
            &item.keeper_hash,
            "clean keeper",
        )?;
        portable_trash::ensure_absent_casefold(library, &item.trash_path)?;
        if portable_trash::sidecar_path(library, &item.trash_id)?.exists() {
            bail!(coded(
                ErrorCode::Conflict,
                format!("trash sidecar already exists: {}", item.trash_id)
            ));
        }
    }
    Ok(())
}

pub(crate) struct CleanRun {
    pub moved: u64,
    pub failed: u64,
    pub errors: Vec<ErrorRecord>,
    pub stopped: bool,
}

/// Execute embedded clean items under an already-open operation id.
pub(crate) fn apply_clean_items_for_op(
    library: &Library,
    plan: &PlanFile,
    op_id: &str,
) -> Result<CleanRun> {
    let clean = plan
        .clean
        .as_ref()
        .ok_or_else(|| coded(ErrorCode::InvalidInput, "clean plan is missing body"))?;
    let mut moved = 0u64;
    let mut failed = 0u64;
    let mut errors: Vec<ErrorRecord> = Vec::new();
    let mut stop = false;
    for item in &clean.items {
        if stop {
            break;
        }
        let check = (|| -> Result<()> {
            if clean.keepers.contains(&item.source) || item.source == item.keeper {
                bail!(coded(ErrorCode::Internal, "keeper protection failed"));
            }
            verify_file_facts(
                library,
                &item.source,
                item.size,
                item.mtime_ns,
                &item.content_hash,
                "clean copy",
            )?;
            verify_file_facts(
                library,
                &item.keeper,
                item.keeper_size,
                item.keeper_mtime_ns,
                &item.keeper_hash,
                "clean keeper",
            )?;
            portable_trash::ensure_absent_casefold(library, &item.trash_path)?;
            if portable_trash::sidecar_path(library, &item.trash_id)?.exists() {
                bail!(coded(
                    ErrorCode::Conflict,
                    format!("trash sidecar already exists: {}", item.trash_id)
                ));
            }
            Ok(())
        })();
        if let Err(err) = check {
            failed += 1;
            let msg = format!("{}: {err}", item.item_id);
            errors.push(ErrorRecord::new(
                error_code(&err),
                "clean",
                item.source.as_str(),
                err.to_string(),
            ));
            append_entry(library, |_| {
                entry(
                    op_id,
                    "clean",
                    "result",
                    &item.item_id,
                    Some(item.source.as_str()),
                    Some(item.trash_path.as_str()),
                    Some(&item.content_hash),
                    Some("failed"),
                    Some(&msg),
                )
            })?;
            stop = true;
            continue;
        }
        append_entry(library, |_| {
            entry(
                op_id,
                "clean",
                "intent",
                &item.item_id,
                Some(item.source.as_str()),
                Some(item.trash_path.as_str()),
                Some(&item.content_hash),
                None,
                None,
            )
        })?;
        let move_result = (|| -> Result<()> {
            portable_trash::ensure_trash_dir(library, &item.trash_id)?;
            let mut sidecar = portable_trash::new_sidecar(item, plan, op_id)?;
            portable_write_new(library, &sidecar)?;
            let src = library.to_absolute(&item.source);
            let dst = library.to_absolute(&item.trash_path);
            fsutil::move_no_replace(&src, &dst)?;
            portable_trash::check_regular_hash(&dst, &item.content_hash, "trash")?;
            if let Some(parent) = dst.parent() {
                fsutil::sync_dir(parent)?;
            }
            sidecar.state = TrashState::Trashed;
            portable_trash::replace_sidecar(library, &sidecar)?;
            Ok(())
        })();
        match move_result {
            Ok(()) => {
                moved += 1;
                append_entry(library, |_| {
                    entry(
                        op_id,
                        "clean",
                        "result",
                        &item.item_id,
                        Some(item.source.as_str()),
                        Some(item.trash_path.as_str()),
                        Some(&item.content_hash),
                        Some("ok"),
                        None,
                    )
                })?;
            }
            Err(err) => {
                failed += 1;
                let msg = format!("{}: {err}", item.item_id);
                errors.push(ErrorRecord::new(
                    error_code(&err),
                    "clean",
                    item.source.as_str(),
                    err.to_string(),
                ));
                let sidecar_prepared = portable_trash::read_sidecar(library, &item.trash_id)
                    .ok()
                    .flatten()
                    .is_some_and(|s| s.state == TrashState::Prepared);
                let src_abs = library.to_absolute(&item.source);
                let dst_abs = library.to_absolute(&item.trash_path);
                if sidecar_prepared && src_abs.is_file() && !dst_abs.exists() {
                    let _ = portable_trash::remove_sidecar(library, &item.trash_id);
                    let _ = portable_trash::remove_empty_trash_dir(library, &item.trash_id);
                }
                append_entry(library, |_| {
                    entry(
                        op_id,
                        "clean",
                        "result",
                        &item.item_id,
                        Some(item.source.as_str()),
                        Some(item.trash_path.as_str()),
                        Some(&item.content_hash),
                        Some("failed"),
                        Some(&msg),
                    )
                })?;
                stop = true;
            }
        }
    }
    Ok(CleanRun {
        moved,
        failed,
        errors,
        stopped: stop,
    })
}

pub(crate) fn apply_clean_plan(library: &Library, plan: PlanFile) -> Result<ApplyReport> {
    if plan.kind != PlanKind::Clean {
        bail!(coded(ErrorCode::InvalidInput, "not a clean plan"));
    }
    if plan.status != PlanStatus::Sealed {
        bail!(coded(
            ErrorCode::Conflict,
            format!("clean plan {} is not sealed", plan.plan_id)
        ));
    }
    clean_preflight(library, &plan)?;
    let clean = plan.clean.clone().unwrap();
    let current_revision = library.read_revision()?;
    let next_revision = if clean.items.is_empty() {
        current_revision
    } else {
        current_revision + 1
    };
    let op_id = format!("op-{}", uuid::Uuid::new_v4().simple());
    let started = now_rfc3339()?;
    append_operation(library, |_| {
        Ok(op_record(
            &op_id,
            "start",
            "clean",
            &plan.plan_id,
            &plan.digest,
            "applying",
            next_revision,
            &started,
            None,
            BTreeMap::new(),
        ))
    })?;
    set_plan_status(library, &plan, PlanStatus::Applying, Some(&op_id))?;

    let run = apply_clean_items_for_op(library, &plan, &op_id)?;
    let moved = run.moved;
    let failed = run.failed;
    let errors = run.errors;
    let mut counts = BTreeMap::new();
    counts.insert("moved".into(), moved);
    counts.insert("failed".into(), failed);
    let final_state = if failed > 0 {
        if moved > 0 { "partial" } else { "failed" }
    } else {
        "applied"
    };
    let finished = now_rfc3339()?;
    append_operation(library, |_| {
        Ok(op_record(
            &op_id,
            "finish",
            "clean",
            &plan.plan_id,
            &plan.digest,
            final_state,
            next_revision,
            &started,
            Some(finished.clone()),
            counts.clone(),
        ))
    })?;
    if next_revision > current_revision {
        library.write_revision(next_revision)?;
    }
    let status = match final_state {
        "applied" => PlanStatus::Applied,
        "partial" => PlanStatus::Partial,
        _ => PlanStatus::Failed,
    };
    set_plan_status(library, &plan, status, Some(&op_id))?;
    portable_trash::rebuild_index(library)?;
    Ok(ApplyReport {
        operation_id: op_id,
        plan_id: plan.plan_id,
        state: final_state.to_string(),
        applied: moved,
        moved,
        copied: 0,
        linked: 0,
        removed: 0,
        skipped: 0,
        failed,
        duplicates: 0,
        removed_dirs: 0,
        errors,
    })
}

fn portable_write_new(library: &Library, sidecar: &TrashSidecar) -> Result<()> {
    portable_trash::write_sidecar_new(library, sidecar)
}

fn clean_operation_blockers(
    library: &Library,
    target: &OperationRecord,
    target_paths: &HashSet<String>,
) -> Result<Vec<String>> {
    let operations = read_operations(library)?;
    let mut starts: HashMap<String, u64> = HashMap::new();
    let mut latest: HashMap<String, OperationRecord> = HashMap::new();
    for record in &operations {
        if record.record == "start" {
            starts.entry(record.op_id.clone()).or_insert(record.seq);
        }
        latest.insert(record.op_id.clone(), record.clone());
    }
    let target_start = starts.get(&target.op_id).copied().unwrap_or(0);
    let mut newer = HashSet::new();
    for (op, start) in &starts {
        if op != &target.op_id && *start > target_start {
            newer.insert(op.as_str());
        }
    }
    // A partial restore of this same clean operation does not block retry.
    let mut ignore = HashSet::new();
    for op in newer.clone() {
        if let Some(record) = latest.get(op)
            && let Ok(plan) = load_stored_plan(library, &record.plan_id)
            && plan.undo_of.as_deref() == Some(target.op_id.as_str())
        {
            ignore.insert(op.to_string());
        }
    }
    let entries = read_entries(library)?;
    let mut blocked = HashSet::new();
    for e in entries {
        if ignore.contains(&e.op_id) || !newer.contains(e.op_id.as_str()) {
            continue;
        }
        if e.src.as_deref().is_some_and(|p| target_paths.contains(p))
            || e.dst.as_deref().is_some_and(|p| target_paths.contains(p))
        {
            blocked.insert(e.op_id);
        }
    }
    let mut list: Vec<String> = blocked.into_iter().collect();
    list.sort();
    Ok(list)
}

pub(crate) fn build_clean_undo_plan(
    library: &Library,
    target: &OperationRecord,
) -> Result<PlanFile> {
    let clean_plan = load_stored_plan(library, &target.plan_id)?;
    let clean = clean_plan
        .clean
        .as_ref()
        .ok_or_else(|| coded(ErrorCode::InvalidInput, "clean operation has no clean plan"))?;
    let results: HashSet<String> = read_entries(library)?
        .into_iter()
        .filter(|e| {
            e.op_id == target.op_id && e.phase == "result" && e.status.as_deref() == Some("ok")
        })
        .map(|e| e.item_id)
        .collect();
    let mut active: Vec<(&CleanItem, Option<TrashSidecar>)> = Vec::new();
    for item in clean.items.iter().filter(|i| results.contains(&i.item_id)) {
        let sidecar = portable_trash::read_sidecar(library, &item.trash_id)?;
        if sidecar
            .as_ref()
            .is_some_and(|s| s.state == TrashState::Restored)
        {
            continue;
        }
        active.push((item, sidecar));
    }
    if active.is_empty() {
        bail!(coded(
            ErrorCode::Conflict,
            format!(
                "operation {} has no remaining trash items to restore",
                target.op_id
            )
        ));
    }
    let target_paths: HashSet<String> = active
        .iter()
        .flat_map(|(i, _)| {
            [
                i.source.as_str().to_string(),
                i.trash_path.as_str().to_string(),
            ]
        })
        .collect();
    let blocked_by = clean_operation_blockers(library, target, &target_paths)?;
    if !blocked_by.is_empty() {
        bail!(coded(
            ErrorCode::Conflict,
            format!(
                "operation {} is blocked by newer operation(s): {}",
                target.op_id,
                blocked_by.join(", ")
            )
        ));
    }
    let mut items = Vec::new();
    let mut warnings = Vec::new();
    for (item, sidecar) in active {
        let mut action = PlanAction::Move;
        let mut item_warnings = Vec::new();
        match sidecar {
            None => {
                action = PlanAction::Blocked;
                item_warnings.push("trash sidecar is missing".to_string());
            }
            Some(s) => {
                if s.state != TrashState::Trashed
                    || s.source != item.source
                    || s.trash_path != item.trash_path
                    || s.content_hash != item.content_hash
                    || s.size != item.size
                {
                    action = PlanAction::Blocked;
                    item_warnings.push("trash sidecar does not match the clean plan".to_string());
                } else {
                    match verify_restore_source(library, item, &s) {
                        Ok(()) => {}
                        Err(err) => {
                            action = PlanAction::Blocked;
                            item_warnings.push(format!("{err}"));
                        }
                    }
                    match portable_trash::ensure_absent_casefold(library, &item.source) {
                        Ok(()) => {}
                        Err(err) => {
                            action = PlanAction::Blocked;
                            item_warnings.push(format!("{err}"));
                        }
                    }
                }
            }
        }
        warnings.extend(item_warnings.clone());
        items.push(RestoreItem {
            item_id: item_id(&library.meta().library_id, &item.source, &item.content_hash),
            trash_id: item.trash_id.clone(),
            original: item.source.clone(),
            trash_path: item.trash_path.clone(),
            content_hash: item.content_hash.clone(),
            size: item.size,
            mtime_ns: item.mtime_ns,
            action,
            warnings: item_warnings,
        });
    }
    if items.is_empty() {
        bail!(coded(
            ErrorCode::Conflict,
            format!(
                "operation {} has no remaining trash items to restore",
                target.op_id
            )
        ));
    }
    warnings.sort();
    warnings.dedup();
    let revision = library.read_revision()?;
    let plan = PlanFile::new_restore(
        &library.meta().library_id,
        revision,
        RestorePlanBody {
            items,
            clean_plan_id: Some(clean_plan.plan_id.clone()),
            clean_operation_id: Some(target.op_id.clone()),
        },
        Some(target.op_id.clone()),
        warnings,
    )?;
    Ok(plan)
}

pub(crate) fn prepare_clean_undo(library: &Library, target: &OperationRecord) -> Result<PlanFile> {
    let plan = build_clean_undo_plan(library, target)?;
    store_new_plan(library, &plan)?;
    Ok(plan)
}

pub fn create_restore_plan(library: &Library, trash_ids: &[String]) -> Result<PlanFile> {
    if trash_ids.is_empty() {
        bail!(coded(
            ErrorCode::InvalidInput,
            "select at least one trash item"
        ));
    }
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    let mut warnings = Vec::new();
    let mut clean_plan_id: Option<String> = None;
    for id in trash_ids {
        if !seen.insert(id.clone()) {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!("duplicate trash id: {id}")
            ));
        }
        let sidecar = portable_trash::read_sidecar(library, id)?
            .ok_or_else(|| coded(ErrorCode::NotFound, format!("trash item {id} not found")))?;
        if sidecar.state != TrashState::Trashed {
            bail!(coded(
                ErrorCode::Conflict,
                format!("trash item {id} is not in the Trashed state")
            ));
        }
        if clean_plan_id.is_none() {
            clean_plan_id = Some(sidecar.clean_plan_id.clone());
        }
        let pseudo = CleanItem {
            item_id: item_id(
                &library.meta().library_id,
                &sidecar.source,
                &sidecar.content_hash,
            ),
            group_id: sidecar.group_id.clone(),
            group_kind: sidecar.group_kind.clone(),
            source: sidecar.source.clone(),
            content_hash: sidecar.content_hash.clone(),
            size: sidecar.size,
            mtime_ns: sidecar.mtime_ns,
            keeper: sidecar.keeper.clone(),
            keeper_hash: sidecar.keeper_hash.clone(),
            keeper_size: 0,
            keeper_mtime_ns: 0,
            trash_id: sidecar.trash_id.clone(),
            trash_path: sidecar.trash_path.clone(),
        };
        let mut action = PlanAction::Move;
        let mut item_warnings = Vec::new();
        if let Err(err) = verify_restore_source(library, &pseudo, &sidecar) {
            action = PlanAction::Blocked;
            item_warnings.push(format!("{err}"));
        }
        if let Err(err) = portable_trash::ensure_absent_casefold(library, &sidecar.source) {
            action = PlanAction::Blocked;
            item_warnings.push(format!("{err}"));
        }
        warnings.extend(item_warnings.clone());
        items.push(RestoreItem {
            item_id: pseudo.item_id,
            trash_id: sidecar.trash_id,
            original: sidecar.source,
            trash_path: sidecar.trash_path,
            content_hash: sidecar.content_hash,
            size: sidecar.size,
            mtime_ns: sidecar.mtime_ns,
            action,
            warnings: item_warnings,
        });
    }
    warnings.sort();
    warnings.dedup();
    let revision = library.read_revision()?;
    let plan = PlanFile::new_restore(
        &library.meta().library_id,
        revision,
        RestorePlanBody {
            items,
            clean_plan_id,
            clean_operation_id: None,
        },
        None,
        warnings,
    )?;
    store_new_plan(library, &plan)?;
    Ok(plan)
}

fn verify_restore_source(
    library: &Library,
    item: &CleanItem,
    sidecar: &TrashSidecar,
) -> Result<()> {
    if sidecar.state != TrashState::Trashed {
        bail!(coded(
            ErrorCode::Conflict,
            format!("trash item is {:?}", sidecar.state)
        ));
    }
    if sidecar.trash_id != item.trash_id
        || sidecar.source != item.source
        || sidecar.trash_path != item.trash_path
        || sidecar.content_hash != item.content_hash
        || sidecar.size != item.size
    {
        bail!(coded(
            ErrorCode::SourceChanged,
            "trash sidecar does not match the restore item"
        ));
    }
    let abs = library.to_absolute(&sidecar.trash_path);
    portable_trash::check_regular_hash(&abs, &sidecar.content_hash, "trash")?;
    let meta = fs::symlink_metadata(&abs)?;
    if meta.len() != sidecar.size {
        bail!(coded(ErrorCode::SourceChanged, "trash item size changed"));
    }
    Ok(())
}

pub(crate) fn restore_preflight(library: &Library, plan: &PlanFile) -> Result<RestorePlanBody> {
    let body = plan
        .restore
        .clone()
        .ok_or_else(|| coded(ErrorCode::InvalidInput, "restore plan is missing body"))?;
    if plan.base_revision != library.read_revision()? {
        bail!(coded(
            ErrorCode::SourceChanged,
            "restore plan is stale: library revision changed"
        ));
    }
    for item in &body.items {
        if item.action == PlanAction::Blocked {
            let detail = item.warnings.join("; ");
            bail!(coded(
                ErrorCode::Conflict,
                format!("restore item {} is blocked: {detail}", item.item_id)
            ));
        }
        if item.action != PlanAction::Move {
            bail!(coded(
                ErrorCode::Conflict,
                "restore item is not approved to move"
            ));
        }
        let sidecar = portable_trash::read_sidecar(library, &item.trash_id)?.ok_or_else(|| {
            coded(
                ErrorCode::SourceChanged,
                format!("trash sidecar is missing: {}", item.trash_id),
            )
        })?;
        if let Some(clean_plan) = &body.clean_plan_id
            && &sidecar.clean_plan_id != clean_plan
        {
            bail!(coded(
                ErrorCode::SourceChanged,
                "trash sidecar belongs to a different clean plan"
            ));
        }
        if let Some(clean_op) = &body.clean_operation_id
            && &sidecar.operation_id != clean_op
        {
            bail!(coded(
                ErrorCode::SourceChanged,
                "trash sidecar belongs to a different clean operation"
            ));
        }
        if sidecar.trash_id != item.trash_id
            || sidecar.source != item.original
            || sidecar.trash_path != item.trash_path
            || sidecar.content_hash != item.content_hash
            || sidecar.size != item.size
        {
            bail!(coded(
                ErrorCode::SourceChanged,
                "trash sidecar does not match the restore plan"
            ));
        }
        let pseudo = CleanItem {
            item_id: item.item_id.clone(),
            group_id: sidecar.group_id.clone(),
            group_kind: sidecar.group_kind.clone(),
            source: sidecar.source.clone(),
            content_hash: sidecar.content_hash.clone(),
            size: sidecar.size,
            mtime_ns: sidecar.mtime_ns,
            keeper: sidecar.keeper.clone(),
            keeper_hash: sidecar.keeper_hash.clone(),
            keeper_size: 0,
            keeper_mtime_ns: 0,
            trash_id: sidecar.trash_id.clone(),
            trash_path: sidecar.trash_path.clone(),
        };
        verify_restore_source(library, &pseudo, &sidecar)?;
        if is_protected(&item.original) {
            bail!(coded(
                ErrorCode::Conflict,
                format!("restore destination is protected: {}", item.original)
            ));
        }
        portable_trash::ensure_absent_casefold(library, &item.original)?;
    }
    Ok(body)
}

pub(crate) struct RestoreRun {
    pub restored: u64,
    pub failed: u64,
    pub errors: Vec<ErrorRecord>,
    pub stopped: bool,
}

pub(crate) fn apply_restore_items_for_op(
    library: &Library,
    _plan: &PlanFile,
    body: &RestorePlanBody,
    op_id: &str,
) -> Result<RestoreRun> {
    let mut restored = 0u64;
    let mut failed = 0u64;
    let mut errors: Vec<ErrorRecord> = Vec::new();
    let mut stop = false;
    for item in &body.items {
        if stop {
            break;
        }
        let sidecar = portable_trash::read_sidecar(library, &item.trash_id)?;
        let check = (|| -> Result<()> {
            let Some(sidecar) = sidecar.as_ref() else {
                bail!(coded(ErrorCode::SourceChanged, "trash sidecar is missing"));
            };
            if sidecar.state != TrashState::Trashed {
                bail!(coded(ErrorCode::Conflict, "trash item is not restorable"));
            }
            let pseudo = CleanItem {
                item_id: item.item_id.clone(),
                group_id: sidecar.group_id.clone(),
                group_kind: sidecar.group_kind.clone(),
                source: sidecar.source.clone(),
                content_hash: sidecar.content_hash.clone(),
                size: sidecar.size,
                mtime_ns: sidecar.mtime_ns,
                keeper: sidecar.keeper.clone(),
                keeper_hash: sidecar.keeper_hash.clone(),
                keeper_size: 0,
                keeper_mtime_ns: 0,
                trash_id: sidecar.trash_id.clone(),
                trash_path: sidecar.trash_path.clone(),
            };
            verify_restore_source(library, &pseudo, sidecar)?;
            portable_trash::ensure_absent_casefold(library, &item.original)?;
            Ok(())
        })();
        if let Err(err) = check {
            failed += 1;
            let msg = format!("{}: {err}", item.item_id);
            errors.push(ErrorRecord::new(
                error_code(&err),
                "restore",
                item.original.as_str(),
                err.to_string(),
            ));
            append_entry(library, |_| {
                entry(
                    &op_id,
                    "restore",
                    "result",
                    &item.item_id,
                    Some(item.trash_path.as_str()),
                    Some(item.original.as_str()),
                    Some(&item.content_hash),
                    Some("failed"),
                    Some(&msg),
                )
            })?;
            stop = true;
            continue;
        }
        append_entry(library, |_| {
            entry(
                &op_id,
                "restore",
                "intent",
                &item.item_id,
                Some(item.trash_path.as_str()),
                Some(item.original.as_str()),
                Some(&item.content_hash),
                None,
                None,
            )
        })?;
        let move_result = (|| -> Result<()> {
            let mut sidecar = sidecar.unwrap();
            sidecar.state = TrashState::Restoring;
            portable_trash::replace_sidecar(library, &sidecar)?;
            let src = library.to_absolute(&item.trash_path);
            let dst = library.to_absolute(&item.original);
            fsutil::move_no_replace(&src, &dst)?;
            portable_trash::check_regular_hash(&dst, &item.content_hash, "restored")?;
            if let Some(parent) = dst.parent() {
                fsutil::sync_dir(parent)?;
            }
            sidecar.state = TrashState::Restored;
            portable_trash::replace_sidecar(library, &sidecar)?;
            Ok(())
        })();
        match move_result {
            Ok(()) => {
                restored += 1;
                append_entry(library, |_| {
                    entry(
                        &op_id,
                        "restore",
                        "result",
                        &item.item_id,
                        Some(item.trash_path.as_str()),
                        Some(item.original.as_str()),
                        Some(&item.content_hash),
                        Some("ok"),
                        None,
                    )
                })?;
            }
            Err(err) => {
                failed += 1;
                let msg = format!("{}: {err}", item.item_id);
                errors.push(ErrorRecord::new(
                    error_code(&err),
                    "restore",
                    item.original.as_str(),
                    err.to_string(),
                ));
                let src_exists = library.to_absolute(&item.trash_path).is_file();
                let dst_exists = library.to_absolute(&item.original).is_file();
                if src_exists && !dst_exists {
                    if let Ok(Some(mut sidecar)) =
                        portable_trash::read_sidecar(library, &item.trash_id)
                    {
                        sidecar.state = TrashState::Trashed;
                        let _ = portable_trash::replace_sidecar(library, &sidecar);
                    }
                }
                append_entry(library, |_| {
                    entry(
                        &op_id,
                        "restore",
                        "result",
                        &item.item_id,
                        Some(item.trash_path.as_str()),
                        Some(item.original.as_str()),
                        Some(&item.content_hash),
                        Some("failed"),
                        Some(&msg),
                    )
                })?;
                stop = true;
            }
        }
    }
    Ok(RestoreRun {
        restored,
        failed,
        errors,
        stopped: stop,
    })
}

pub(crate) fn apply_restore_plan(library: &Library, plan: PlanFile) -> Result<ApplyReport> {
    if plan.kind != PlanKind::Undo || plan.restore.is_none() {
        bail!(coded(ErrorCode::InvalidInput, "not a restore plan"));
    }
    if plan.status != PlanStatus::Sealed {
        bail!(coded(
            ErrorCode::Conflict,
            format!("restore plan {} is not sealed", plan.plan_id)
        ));
    }
    let body = restore_preflight(library, &plan)?;
    let current_revision = library.read_revision()?;
    let next_revision = current_revision + 1;
    let op_id = format!("op-{}", uuid::Uuid::new_v4().simple());
    let started = now_rfc3339()?;
    append_operation(library, |_| {
        Ok(op_record(
            &op_id,
            "start",
            "restore",
            &plan.plan_id,
            &plan.digest,
            "applying",
            next_revision,
            &started,
            None,
            BTreeMap::new(),
        ))
    })?;
    set_plan_status(library, &plan, PlanStatus::Applying, Some(&op_id))?;
    let run = apply_restore_items_for_op(library, &plan, &body, &op_id)?;
    let restored = run.restored;
    let failed = run.failed;
    let errors = run.errors;
    let mut counts = BTreeMap::new();
    counts.insert("moved".into(), restored);
    counts.insert("failed".into(), failed);
    let final_state = if failed > 0 {
        if restored > 0 { "partial" } else { "failed" }
    } else {
        "applied"
    };
    let finished = now_rfc3339()?;
    append_operation(library, |_| {
        Ok(op_record(
            &op_id,
            "finish",
            "restore",
            &plan.plan_id,
            &plan.digest,
            final_state,
            next_revision,
            &started,
            Some(finished.clone()),
            counts.clone(),
        ))
    })?;
    library.write_revision(next_revision)?;
    let status = match final_state {
        "applied" => PlanStatus::Applied,
        "partial" => PlanStatus::Partial,
        _ => PlanStatus::Failed,
    };
    set_plan_status(library, &plan, status, Some(&op_id))?;
    portable_trash::rebuild_index(library)?;
    Ok(ApplyReport {
        operation_id: op_id,
        plan_id: plan.plan_id,
        state: final_state.to_string(),
        applied: restored,
        moved: restored,
        copied: 0,
        linked: 0,
        removed: 0,
        skipped: 0,
        failed,
        duplicates: 0,
        removed_dirs: 0,
        errors,
    })
}

pub fn preview_empty_trash(library: &Library, ids: Option<&[String]>) -> Result<EmptyPreview> {
    let sidecars = portable_trash::list_sidecars(library)?;
    let mut selected: Vec<TrashSidecar> = match ids {
        Some(ids) => {
            let mut out = Vec::new();
            let mut seen = HashSet::new();
            for id in ids {
                if !seen.insert(id) {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        format!("duplicate trash id: {id}")
                    ));
                }
                let sidecar = sidecars
                    .iter()
                    .find(|s| &s.trash_id == id)
                    .cloned()
                    .ok_or_else(|| {
                        coded(ErrorCode::NotFound, format!("trash item {id} not found"))
                    })?;
                if sidecar.state != TrashState::Trashed {
                    bail!(coded(
                        ErrorCode::Conflict,
                        format!("trash item {id} is not Trashed")
                    ));
                }
                out.push(sidecar);
            }
            out
        }
        None => sidecars
            .into_iter()
            .filter(|s| s.state == TrashState::Trashed)
            .collect(),
    };
    selected.sort_by(|a, b| a.trash_id.cmp(&b.trash_id));
    for sidecar in &selected {
        let abs = library.to_absolute(&sidecar.trash_path);
        let meta = fs::symlink_metadata(&abs).map_err(|_| {
            coded(
                ErrorCode::SourceMissing,
                format!("trash file is missing: {}", sidecar.trash_path),
            )
        })?;
        if meta.file_type().is_symlink() || !meta.file_type().is_file() {
            bail!(coded(
                ErrorCode::SourceChanged,
                format!("trash file is not regular: {}", sidecar.trash_path)
            ));
        }
        portable_trash::check_regular_hash(&abs, &sidecar.content_hash, "trash")?;
    }
    Ok(EmptyPreview {
        items: selected.len(),
        bytes: selected.iter().map(|s| s.size).sum(),
        trash_ids: selected.into_iter().map(|s| s.trash_id).collect(),
    })
}

pub fn empty_trash(
    library: &Library,
    ids: Option<&[String]>,
    confirm: bool,
) -> Result<EmptyReport> {
    if !confirm {
        bail!(coded(
            ErrorCode::Conflict,
            "empty trash needs explicit confirmation with item count and bytes"
        ));
    }
    let preview = preview_empty_trash(library, ids)?;
    if preview.items == 0 {
        bail!(coded(ErrorCode::Conflict, "no trash items selected"));
    }
    let current_revision = library.read_revision()?;
    let next_revision = current_revision + 1;
    let op_id = format!("op-{}", uuid::Uuid::new_v4().simple());
    let started = now_rfc3339()?;
    append_operation(library, |_| {
        Ok(op_record(
            &op_id,
            "start",
            "empty_trash",
            "",
            "",
            "applying",
            next_revision,
            &started,
            None,
            BTreeMap::new(),
        ))
    })?;
    let mut deleted = 0u64;
    let mut deleted_bytes = 0u64;
    let mut failed = 0u64;
    let mut errors = Vec::new();
    let mut stop = false;
    for id in &preview.trash_ids {
        if stop {
            break;
        }
        let Some(sidecar) = portable_trash::read_sidecar(library, id)? else {
            failed += 1;
            errors.push(format!("{id}: sidecar missing"));
            stop = true;
            continue;
        };
        let item_id = format!("empty-{}", sidecar.trash_id);
        let check = (|| -> Result<()> {
            if sidecar.state != TrashState::Trashed {
                bail!(coded(ErrorCode::Conflict, "trash item is not Trashed"));
            }
            let abs = library.to_absolute(&sidecar.trash_path);
            portable_trash::check_regular_hash(&abs, &sidecar.content_hash, "trash")?;
            Ok(())
        })();
        if let Err(err) = check {
            failed += 1;
            errors.push(format!("{item_id}: {err}"));
            append_entry(library, |_| {
                entry(
                    &op_id,
                    "empty_trash",
                    "result",
                    &item_id,
                    Some(sidecar.trash_path.as_str()),
                    None,
                    Some(&sidecar.content_hash),
                    Some("failed"),
                    Some(&err.to_string()),
                )
            })?;
            stop = true;
            continue;
        }
        append_entry(library, |_| {
            entry(
                &op_id,
                "empty_trash",
                "intent",
                &item_id,
                Some(sidecar.trash_path.as_str()),
                None,
                Some(&sidecar.content_hash),
                None,
                None,
            )
        })?;
        let delete_result = (|| -> Result<()> {
            let abs = library.to_absolute(&sidecar.trash_path);
            fs::remove_file(&abs)?;
            if let Some(parent) = abs.parent() {
                fsutil::sync_dir(parent)?;
            }
            portable_trash::remove_sidecar(library, &sidecar.trash_id)?;
            portable_trash::remove_empty_trash_dir(library, &sidecar.trash_id)?;
            Ok(())
        })();
        match delete_result {
            Ok(()) => {
                deleted += 1;
                deleted_bytes += sidecar.size;
                append_entry(library, |_| {
                    entry(
                        &op_id,
                        "empty_trash",
                        "result",
                        &item_id,
                        Some(sidecar.trash_path.as_str()),
                        None,
                        Some(&sidecar.content_hash),
                        Some("ok"),
                        None,
                    )
                })?;
            }
            Err(err) => {
                failed += 1;
                errors.push(format!("{item_id}: {err}"));
                append_entry(library, |_| {
                    entry(
                        &op_id,
                        "empty_trash",
                        "result",
                        &item_id,
                        Some(sidecar.trash_path.as_str()),
                        None,
                        Some(&sidecar.content_hash),
                        Some("failed"),
                        Some(&err.to_string()),
                    )
                })?;
                stop = true;
            }
        }
    }
    let mut counts = BTreeMap::new();
    counts.insert("deleted".into(), deleted);
    counts.insert("failed".into(), failed);
    let final_state = if failed > 0 {
        if deleted > 0 { "partial" } else { "failed" }
    } else {
        "applied"
    };
    let finished = now_rfc3339()?;
    append_operation(library, |_| {
        Ok(op_record(
            &op_id,
            "finish",
            "empty_trash",
            "",
            "",
            final_state,
            next_revision,
            &started,
            Some(finished.clone()),
            counts.clone(),
        ))
    })?;
    library.write_revision(next_revision)?;
    portable_trash::rebuild_index(library)?;
    Ok(EmptyReport {
        operation_id: op_id,
        state: final_state.to_string(),
        deleted,
        bytes: deleted_bytes,
        errors,
    })
}

fn append_result(
    library: &Library,
    op_id: &str,
    kind: &str,
    item_id: &str,
    src: Option<&str>,
    dst: Option<&str>,
    hash: Option<&str>,
    status: &str,
    error: Option<&str>,
) -> Result<()> {
    append_entry(library, |_| {
        entry(
            op_id,
            kind,
            "result",
            item_id,
            src,
            dst,
            hash,
            Some(status),
            error,
        )
    })?;
    Ok(())
}

/// Settle interrupted clean, restore, and empty-trash operations. Never deletes
/// a source file to make an operation look complete.
pub fn reconcile(library: &Library) -> Result<()> {
    let operations = read_operations(library)?;
    let mut latest: BTreeMap<String, OperationRecord> = BTreeMap::new();
    for record in &operations {
        latest.insert(record.op_id.clone(), record.clone());
    }
    let applying: Vec<OperationRecord> = latest
        .values()
        .filter(|r| {
            r.state == "applying" && matches!(r.kind.as_str(), "clean" | "restore" | "empty_trash")
        })
        .cloned()
        .collect();
    if applying.is_empty() {
        return Ok(());
    }
    let entries = read_entries(library)?;
    let mut max_revision = library.read_revision()?;
    for record in &applying {
        max_revision = max_revision.max(record.revision);
    }
    for record in applying {
        let op_entries: Vec<&EntryRecord> =
            entries.iter().filter(|e| e.op_id == record.op_id).collect();
        let done: HashSet<String> = op_entries
            .iter()
            .filter(|e| e.phase == "result")
            .map(|e| e.item_id.clone())
            .collect();
        let pending: Vec<&EntryRecord> = op_entries
            .iter()
            .copied()
            .filter(|e| e.phase == "intent" && !done.contains(&e.item_id))
            .collect();
        if record.kind == "empty_trash" {
            for e in pending {
                let Some(src) = e.src.as_deref() else {
                    continue;
                };
                let rel = match RelPath::parse(src) {
                    Ok(rel) => rel,
                    Err(_) => continue,
                };
                let Some(trash_id) = portable_trash::parse_trash_id_from_path(&rel) else {
                    continue;
                };
                let file_exists = library.to_absolute(&rel).is_file();
                let sidecar_exists = portable_trash::sidecar_path(library, trash_id)?.is_file();
                let (status, error) = if !file_exists && !sidecar_exists {
                    ("ok", None)
                } else if !file_exists && sidecar_exists {
                    let _ = portable_trash::remove_sidecar(library, trash_id);
                    let _ = portable_trash::remove_empty_trash_dir(library, trash_id);
                    ("ok", None)
                } else {
                    (
                        "failed",
                        Some("reconcile: trash file still exists; left in place"),
                    )
                };
                append_result(
                    library,
                    &record.op_id,
                    "empty_trash",
                    &e.item_id,
                    Some(&rel.as_str().to_string()),
                    None,
                    e.hash.as_deref(),
                    status,
                    error,
                )?;
            }
        } else {
            let plan = load_stored_plan(library, &record.plan_id)?;
            if record.kind == "clean" {
                let clean = plan.clean.as_ref().ok_or_else(|| {
                    coded(ErrorCode::InvalidInput, "clean operation has no clean plan")
                })?;
                for e in pending {
                    let Some(item) = clean.items.iter().find(|i| i.item_id == e.item_id) else {
                        continue;
                    };
                    let src = library.to_absolute(&item.source);
                    let dst = library.to_absolute(&item.trash_path);
                    let src_ok =
                        portable_trash::check_regular_hash(&src, &item.content_hash, "source")
                            .is_ok();
                    let dst_ok =
                        portable_trash::check_regular_hash(&dst, &item.content_hash, "trash")
                            .is_ok();
                    let (status, error) = if dst_ok && !src_ok {
                        match portable_trash::read_sidecar(library, &item.trash_id)? {
                            Some(mut sidecar) if sidecar.state == TrashState::Prepared => {
                                sidecar.state = TrashState::Trashed;
                                portable_trash::replace_sidecar(library, &sidecar)?;
                                ("ok", None)
                            }
                            Some(sidecar) if sidecar.state == TrashState::Trashed => ("ok", None),
                            Some(_) => (
                                "failed",
                                Some("reconcile: trash sidecar has unexpected state"),
                            ),
                            None => {
                                let mut sidecar =
                                    portable_trash::new_sidecar(item, &plan, &record.op_id)?;
                                sidecar.state = TrashState::Trashed;
                                portable_trash::write_sidecar_new(library, &sidecar)?;
                                ("ok", None)
                            }
                        }
                    } else if src_ok && !dst_ok {
                        if let Some(sidecar) =
                            portable_trash::read_sidecar(library, &item.trash_id)?
                            && sidecar.state == TrashState::Prepared
                        {
                            let _ = portable_trash::remove_sidecar(library, &item.trash_id);
                            let _ = portable_trash::remove_empty_trash_dir(library, &item.trash_id);
                        }
                        ("failed", Some("reconcile: source remains"))
                    } else if src_ok && dst_ok {
                        (
                            "failed",
                            Some("reconcile: source and trash both exist; left in place"),
                        )
                    } else {
                        (
                            "failed",
                            Some("reconcile: neither source nor trash verified"),
                        )
                    };
                    append_result(
                        library,
                        &record.op_id,
                        "clean",
                        &item.item_id,
                        Some(item.source.as_str()),
                        Some(item.trash_path.as_str()),
                        Some(&item.content_hash),
                        status,
                        error,
                    )?;
                }
            } else {
                let body = plan.restore.as_ref().ok_or_else(|| {
                    coded(
                        ErrorCode::InvalidInput,
                        "restore operation has no restore plan",
                    )
                })?;
                for e in pending {
                    let Some(item) = body.items.iter().find(|i| i.item_id == e.item_id) else {
                        continue;
                    };
                    let src = library.to_absolute(&item.trash_path);
                    let dst = library.to_absolute(&item.original);
                    let src_ok =
                        portable_trash::check_regular_hash(&src, &item.content_hash, "trash")
                            .is_ok();
                    let dst_ok =
                        portable_trash::check_regular_hash(&dst, &item.content_hash, "restored")
                            .is_ok();
                    let sidecar = portable_trash::read_sidecar(library, &item.trash_id)?;
                    let (status, error) = if dst_ok && !src_ok {
                        if let Some(mut sidecar) = sidecar {
                            if sidecar.state != TrashState::Restored {
                                sidecar.state = TrashState::Restored;
                                portable_trash::replace_sidecar(library, &sidecar)?;
                            }
                            ("ok", None)
                        } else {
                            (
                                "failed",
                                Some("reconcile: restored file exists but sidecar is missing"),
                            )
                        }
                    } else if src_ok && !dst_ok {
                        if let Some(mut sidecar) = sidecar
                            && sidecar.state == TrashState::Restoring
                        {
                            sidecar.state = TrashState::Trashed;
                            portable_trash::replace_sidecar(library, &sidecar)?;
                        }
                        ("failed", Some("reconcile: trash source remains"))
                    } else if src_ok && dst_ok {
                        (
                            "failed",
                            Some("reconcile: original and trash both exist; left in place"),
                        )
                    } else {
                        (
                            "failed",
                            Some("reconcile: neither original nor trash verified"),
                        )
                    };
                    append_result(
                        library,
                        &record.op_id,
                        "restore",
                        &item.item_id,
                        Some(item.trash_path.as_str()),
                        Some(item.original.as_str()),
                        Some(&item.content_hash),
                        status,
                        error,
                    )?;
                }
            }
        }
        let all_entries = read_entries(library)?;
        let mut counts = BTreeMap::new();
        let mut failed = 0u64;
        let mut moved = 0u64;
        for e in all_entries
            .iter()
            .filter(|e| e.op_id == record.op_id && e.phase == "result")
        {
            match (record.kind.as_str(), e.status.as_deref()) {
                (_, Some("ok")) => moved += 1,
                (_, _) => failed += 1,
            }
        }
        counts.insert("moved".into(), moved);
        counts.insert("failed".into(), failed);
        let finished = now_rfc3339()?;
        append_operation(library, |_| {
            Ok(op_record(
                &record.op_id,
                "finish",
                &record.kind,
                &record.plan_id,
                &record.plan_digest,
                "partial",
                record.revision,
                &record.started,
                Some(finished.clone()),
                counts.clone(),
            ))
        })?;
        if !record.plan_id.is_empty() {
            if let Ok(mut plan) = load_stored_plan(library, &record.plan_id) {
                plan.status = PlanStatus::Partial;
                plan.operation_id = Some(record.op_id.clone());
                replace_plan(library, &plan)?;
            }
        }
    }
    if max_revision > library.read_revision()? {
        library.write_revision(max_revision)?;
    }
    portable_trash::rebuild_index(library)?;
    Ok(())
}
