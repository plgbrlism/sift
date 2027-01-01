use anyhow::{Result, bail};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use uuid::Uuid;
use walkdir::WalkDir;

use crate::error::{ErrorCode, ErrorRecord, coded, error_code};
use crate::fsutil;
use crate::journal::{
    EntryRecord, OperationRecord, append_entry, append_entry_deferred, append_operation,
    read_entries, read_operations,
};
use crate::library::{Library, now_rfc3339};
use crate::paths::{ensure_no_symlink, is_protected};
use crate::plan::{
    PathScope, PlanAction, PlanFile, PlanItem, PlanKind, PlanStatus, load_plan_file,
    load_stored_plan, replace_plan,
};
use crate::progress::{Progress, ProgressMode};

#[derive(Debug, Serialize)]
pub struct ApplyReport {
    pub operation_id: String,
    pub plan_id: String,
    pub state: String,
    pub applied: u64,
    pub moved: u64,
    pub copied: u64,
    pub linked: u64,
    pub removed: u64,
    pub skipped: u64,
    pub failed: u64,
    pub duplicates: u64,
    pub removed_dirs: u64,
    pub errors: Vec<ErrorRecord>,
}

fn item_error(err: &anyhow::Error, stage: &str, path: &str) -> ErrorRecord {
    ErrorRecord::new(error_code(err), stage, path, err.to_string())
}

fn mtime_ns(meta: &fs::Metadata) -> i64 {
    match meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
    {
        Some(d) => d.as_nanos().min(i64::MAX as u128) as i64,
        None => 0,
    }
}

pub fn resolve_plan(library: &Library, target: &str) -> Result<PlanFile> {
    if target.starts_with("p-") && !target.ends_with(".json") {
        return load_stored_plan(library, target);
    }
    let path = Path::new(target);
    if !path.exists() && !target.ends_with(".json") {
        return load_stored_plan(library, target);
    }
    let file = load_plan_file(path)?;
    let stored = load_stored_plan(library, &file.plan_id)?;
    if file.digest != stored.digest {
        bail!(coded(
            ErrorCode::SourceChanged,
            "plan file digest is not the current sealed plan; refresh or use the stored plan"
        ));
    }
    Ok(stored)
}

fn check_source(library: &Library, item: &PlanItem) -> Result<(PathBuf, fs::Metadata)> {
    let abs = item.source_abs(library.root());
    if item.source_scope == PathScope::Library {
        if is_protected(&item.source) {
            bail!(coded(
                ErrorCode::InvalidInput,
                "source is in a protected folder"
            ));
        }
        ensure_no_symlink(library.root(), &item.source)?;
    }
    let meta = match fs::symlink_metadata(&abs) {
        Ok(m) => m,
        Err(_) => bail!(coded(
            ErrorCode::SourceChanged,
            format!("source is missing: {}", item.source_key())
        )),
    };
    if !meta.file_type().is_file() {
        bail!(coded(
            ErrorCode::SourceChanged,
            format!("source is not a regular file: {}", item.source_key())
        ));
    }
    if meta.len() != item.size || mtime_ns(&meta) != item.mtime_ns {
        bail!(coded(
            ErrorCode::SourceChanged,
            format!("source metadata changed: {}", item.source_key())
        ));
    }
    Ok((abs, meta))
}

fn check_destination_policy(plan: &PlanFile, item: &PlanItem) -> Result<()> {
    if item.destination_scope == PathScope::Library && is_protected(&item.destination) {
        bail!(coded(
            ErrorCode::Conflict,
            "plan item references a protected destination"
        ));
    }
    if plan.kind == PlanKind::Undo {
        return Ok(());
    }
    let mode = plan
        .mode
        .ok_or_else(|| coded(ErrorCode::InvalidInput, "sort plan has no mode"))?;
    let dest = item.destination.as_str();
    if !mode.allows_destination(dest) {
        bail!(coded(
            ErrorCode::InvalidInput,
            format!("destination is outside {}: {dest}", mode.tree_prefix())
        ));
    }
    Ok(())
}

fn dir_names<'a>(
    dir: &Path,
    cache: &'a mut HashMap<PathBuf, std::collections::HashSet<String>>,
) -> &'a std::collections::HashSet<String> {
    cache.entry(dir.to_path_buf()).or_insert_with(|| {
        fs::read_dir(dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(|s| s.to_lowercase()))
            .collect()
    })
}

fn check_case_collision(
    dir: &Path,
    part: &str,
    key: &str,
    cache: &mut HashMap<PathBuf, std::collections::HashSet<String>>,
) -> Result<()> {
    let folded = part.to_lowercase();
    if dir.is_dir() {
        let names = dir_names(dir, cache);
        if names.contains(&folded) {
            // Exact match is handled by metadata below; only different case blocks here.
            let exact = dir.join(part);
            if fs::symlink_metadata(&exact).is_err() {
                bail!(coded(
                    ErrorCode::Conflict,
                    format!("case-folded destination collision: {key} conflicts with another name")
                ));
            }
        }
    }
    Ok(())
}

/// Check destination absence and case-folded component collisions.
fn check_destination_absent(
    library: &Library,
    item: &PlanItem,
    cache: &mut HashMap<PathBuf, std::collections::HashSet<String>>,
) -> Result<()> {
    let abs = item.destination_abs(library.root());
    let library_scope = item.destination_scope == PathScope::Library;
    if library_scope {
        ensure_no_symlink(library.root(), &item.destination)?;
        let mut current = library.root().to_path_buf();
        let parts: Vec<&str> = item.destination.as_str().split('/').collect();
        for (index, part) in parts.iter().enumerate() {
            check_case_collision(&current, part, &item.destination_key(), cache)?;
            if !current.join(part).exists() {
                return Ok(());
            }
            current.push(part);
            let meta = fs::symlink_metadata(&current)?;
            if index + 1 == parts.len() {
                bail!(coded(
                    ErrorCode::Conflict,
                    format!("destination already exists: {}", item.destination_key())
                ));
            }
            if !meta.is_dir() {
                bail!(coded(
                    ErrorCode::Conflict,
                    format!(
                        "destination path component is not a directory: {}",
                        item.destination_key()
                    )
                ));
            }
        }
        return Ok(());
    }
    let Some(parent) = abs.parent() else {
        bail!(coded(ErrorCode::InvalidInput, "destination has no parent"));
    };
    if !parent.is_dir() {
        bail!(coded(
            ErrorCode::NotFound,
            format!(
                "external destination folder is missing: {}",
                parent.display()
            )
        ));
    }
    if let Some(name) = abs.file_name().and_then(|n| n.to_str()) {
        check_case_collision(parent, name, &item.destination_key(), cache)?;
    }
    if fs::symlink_metadata(&abs).is_ok() {
        bail!(coded(
            ErrorCode::Conflict,
            format!("destination already exists: {}", item.destination_key())
        ));
    }
    Ok(())
}

enum Prepared {
    Move,
    InPlace,
    Skip,
    Exclude,
}

impl Prepared {
    fn from_action(_plan: &PlanFile, action: PlanAction) -> Result<Self> {
        match action {
            PlanAction::Move => Ok(Self::Move),
            PlanAction::InPlace => Ok(Self::InPlace),
            PlanAction::Skip => Ok(Self::Skip),
            PlanAction::Exclude => Ok(Self::Exclude),
            PlanAction::Blocked => bail!(coded(
                ErrorCode::Conflict,
                "plan contains a blocked item; refresh or edit the plan before apply"
            )),
        }
    }
}

fn preflight(library: &Library, plan: &PlanFile) -> Result<Vec<(usize, Prepared)>> {
    let mut prepared = Vec::with_capacity(plan.items.len());
    let mut collision_cache = HashMap::new();
    for (index, item) in plan.items.iter().enumerate() {
        let action = Prepared::from_action(plan, item.action)?;
        match action {
            Prepared::Move => {
                check_destination_policy(plan, item)?;
                check_source(library, item)?;
                if item.source_scope == item.destination_scope
                    && item.source_key() == item.destination_key()
                {
                    bail!(coded(
                        ErrorCode::Conflict,
                        format!("move source equals destination: {}", item.source)
                    ));
                }
                check_destination_absent(library, item, &mut collision_cache)?;
            }
            Prepared::InPlace => {
                check_destination_policy(plan, item)?;
                if item.source_scope != item.destination_scope
                    || item.source_key() != item.destination_key()
                {
                    bail!(coded(
                        ErrorCode::Conflict,
                        format!("in_place item paths differ: {}", item.source)
                    ));
                }
                check_source(library, item)?;
            }
            Prepared::Skip | Prepared::Exclude => {}
        }
        prepared.push((index, action));
    }

    let mut destinations = HashMap::new();
    let mut sources = HashSet::new();
    for (index, item) in plan.items.iter().enumerate() {
        if matches!(item.action, PlanAction::Move | PlanAction::InPlace)
            && !sources.insert(item.source_key().to_lowercase())
        {
            bail!(coded(
                ErrorCode::Conflict,
                format!("source appears more than once in plan: {}", item.source)
            ));
        }
        if matches!(item.action, PlanAction::Move)
            && destinations
                .insert(item.destination_key().to_lowercase(), index)
                .is_some()
        {
            bail!(coded(
                ErrorCode::Conflict,
                format!("duplicate destination in plan: {}", item.destination)
            ));
        }
    }
    Ok(prepared)
}

fn set_plan_status(
    library: &Library,
    plan_id: &str,
    status: PlanStatus,
    operation_id: Option<&str>,
) -> Result<()> {
    let mut plan = load_stored_plan(library, plan_id)?;
    plan.status = status;
    plan.operation_id = operation_id.map(str::to_string);
    replace_plan(library, &plan)
}

fn entry(
    op_id: &str,
    item: &PlanItem,
    phase: &str,
    status: Option<&str>,
    error: Option<&str>,
) -> Result<EntryRecord> {
    entry_kind(op_id, item, "move", phase, status, error)
}

fn entry_kind(
    op_id: &str,
    item: &PlanItem,
    kind: &str,
    phase: &str,
    status: Option<&str>,
    error: Option<&str>,
) -> Result<EntryRecord> {
    Ok(EntryRecord {
        seq: 0,
        op_id: op_id.to_string(),
        kind: kind.to_string(),
        phase: phase.to_string(),
        item_id: item.item_id.clone(),
        path_scope: if item.source_scope == PathScope::External
            || item.destination_scope == PathScope::External
        {
            "external".to_string()
        } else {
            "library".to_string()
        },
        src: Some(item.source_key()),
        dst: Some(item.destination_key()),
        hash: Some(item.content_hash.clone()),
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
    plan: &PlanFile,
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
        kind: plan.kind.as_str().to_string(),
        mode: plan.mode.map(|m| m.as_str().to_string()),
        plan_id: plan.plan_id.clone(),
        plan_digest: plan.digest.clone(),
        state: state.to_string(),
        revision,
        started: started.to_string(),
        finished,
        counts,
        checksum: String::new(),
    }
}

pub fn apply_plan(library: &Library, target: &str) -> Result<ApplyReport> {
    let progress = Progress::new("plan.apply", &library.state_dir(), ProgressMode::Never);
    apply_plan_with_progress(library, target, &progress)
}

pub fn apply_plan_with_progress(
    library: &Library,
    target: &str,
    progress: &Progress,
) -> Result<ApplyReport> {
    let plan = resolve_plan(library, target)?;
    plan.validate_shape()?;
    if plan.library_id != library.meta().library_id {
        bail!(coded(
            ErrorCode::SourceChanged,
            "plan belongs to a different library"
        ));
    }
    if plan.kind == PlanKind::Clean {
        return crate::trash_flow::apply_clean_plan(library, plan);
    }
    if plan.kind == PlanKind::Undo && plan.restore.is_some() && plan.items.is_empty() {
        return crate::trash_flow::apply_restore_plan(library, plan);
    }
    if plan.kind == PlanKind::Dedup {
        bail!(coded(
            ErrorCode::InvalidInput,
            "dedup plans are for review and clean planning; they do not move files"
        ));
    }
    if !matches!(plan.kind, PlanKind::Sort | PlanKind::Undo) {
        bail!(coded(
            ErrorCode::InvalidInput,
            "this engine applies sort and undo plans only"
        ));
    }
    match plan.status {
        PlanStatus::Sealed => {}
        PlanStatus::Applied | PlanStatus::Partial | PlanStatus::Stopped => {
            bail!(coded(
                ErrorCode::Conflict,
                format!(
                    "plan {} was already applied as operation {}",
                    plan.plan_id,
                    plan.operation_id.as_deref().unwrap_or("unknown")
                )
            ));
        }
        _ => {
            bail!(coded(
                ErrorCode::Conflict,
                format!(
                    "plan {} is not sealed for apply ({:?})",
                    plan.plan_id, plan.status
                )
            ));
        }
    }
    let current_revision = library.read_revision()?;
    if current_revision != plan.base_revision {
        bail!(coded(
            ErrorCode::SourceChanged,
            format!(
                "plan is stale: base revision {} but library revision is {}",
                plan.base_revision, current_revision
            )
        ));
    }
    let prepared = preflight(library, &plan)?;
    let cleanup_active = plan.exact_cleanup_active();
    if cleanup_active {
        crate::trash_flow::clean_preflight(library, &plan)?;
    }
    let restore_body = if plan.kind == PlanKind::Undo && plan.restore.is_some() {
        Some(crate::trash_flow::restore_preflight(library, &plan)?)
    } else {
        None
    };
    let expected_moves = plan
        .items
        .iter()
        .filter(|item| item.action == PlanAction::Move)
        .count() as u64;
    let expected_restore = restore_body
        .as_ref()
        .map(|body| {
            body.items
                .iter()
                .filter(|item| item.action == PlanAction::Move)
                .count() as u64
        })
        .unwrap_or(0);
    let op_id = format!("op-{}", Uuid::new_v4().simple());
    let started = now_rfc3339()?;
    let mut counts = BTreeMap::new();
    append_operation(library, |_| {
        Ok(op_record(
            &op_id,
            "start",
            &plan,
            "applying",
            current_revision,
            &started,
            None,
            BTreeMap::new(),
        ))
    })?;
    set_plan_status(library, &plan.plan_id, PlanStatus::Applying, Some(&op_id))?;

    // Journal every move intent durably before touching the filesystem.
    let mut intents = Vec::with_capacity(prepared.len());
    for (index, action) in &prepared {
        if matches!(action, Prepared::Move) {
            let item = &plan.items[*index];
            intents.push(entry(&op_id, item, "intent", None, None)?);
        }
    }
    crate::journal::append_entries_batch(library, intents, true)?;

    let mut applied = 0u64;
    let mut moved = 0u64;
    let copied = 0u64;
    let linked = 0u64;
    let mut removed = 0u64;
    let mut skipped = 0u64;
    let mut failed = 0u64;
    let mut duplicates_removed = 0u64;
    let mut restored = 0u64;
    let mut prune_parents: Vec<PathBuf> = Vec::new();
    let mut sync_dirs: HashSet<PathBuf> = HashSet::new();
    let mut errors: Vec<ErrorRecord> = Vec::new();
    let mut stop = false;
    let mut stopped = false;
    progress.set_phase("apply", prepared.len() as u64, "files");
    if cleanup_active {
        let run = crate::trash_flow::apply_clean_items_for_op(library, &plan, &op_id)?;
        duplicates_removed = run.moved;
        removed += run.moved;
        applied += run.moved;
        failed += run.failed;
        errors.extend(run.errors);
        if run.stopped {
            stop = true;
        }
    }

    let mut results: Vec<EntryRecord> = Vec::new();
    for (index, action) in prepared {
        let item = &plan.items[index];
        if stop {
            break;
        }
        if progress.is_cancelled() {
            stopped = true;
            break;
        }
        match action {
            Prepared::Skip => {
                skipped += 1;
                results.push(entry(&op_id, item, "result", Some("skipped"), None)?);
            }
            Prepared::Exclude => {
                results.push(entry(&op_id, item, "result", Some("excluded"), None)?);
            }
            Prepared::InPlace => {
                if let Err(err) = check_source(library, item) {
                    failed += 1;
                    errors.push(item_error(&err, "recheck", &item.source_key()));
                    results.push(entry(
                        &op_id,
                        item,
                        "result",
                        Some("failed"),
                        Some(&err.to_string()),
                    )?);
                    stop = true;
                } else {
                    skipped += 1;
                    results.push(entry(&op_id, item, "result", Some("in_place"), None)?);
                }
            }
            Prepared::Move => {
                if let Err(err) = check_source(library, item) {
                    failed += 1;
                    errors.push(item_error(&err, "source_recheck", &item.source_key()));
                    results.push(entry(
                        &op_id,
                        item,
                        "result",
                        Some("failed"),
                        Some(&err.to_string()),
                    )?);
                    stop = true;
                    continue;
                }
                if fs::symlink_metadata(item.destination_abs(library.root())).is_ok() {
                    let err = coded(
                        ErrorCode::Conflict,
                        format!("destination already exists: {}", item.destination_key()),
                    );
                    failed += 1;
                    errors.push(item_error(
                        &err,
                        "destination_recheck",
                        &item.destination_key(),
                    ));
                    results.push(entry(
                        &op_id,
                        item,
                        "result",
                        Some("failed"),
                        Some(&err.to_string()),
                    )?);
                    stop = true;
                    continue;
                }
                let src = item.source_abs(library.root());
                let dst = item.destination_abs(library.root());
                match fsutil::move_no_replace_deferred(&src, &dst) {
                    Ok(()) => {
                        if let Some(p) = src.parent() {
                            sync_dirs.insert(p.to_path_buf());
                        }
                        if let Some(p) = dst.parent() {
                            sync_dirs.insert(p.to_path_buf());
                        }
                        let verified = fs::symlink_metadata(&dst)
                            .map(|m| {
                                m.file_type().is_file()
                                    && m.len() == item.size
                                    && mtime_ns(&m) == item.mtime_ns
                            })
                            .unwrap_or(false);
                        if verified {
                            moved += 1;
                            applied += 1;
                            if item.source_scope == PathScope::Library
                                && let Some(parent) = src.parent()
                            {
                                prune_parents.push(parent.to_path_buf());
                            }
                            results.push(entry(&op_id, item, "result", Some("ok"), None)?);
                        } else {
                            failed += 1;
                            let err = coded(
                                ErrorCode::SourceChanged,
                                format!(
                                    "destination verification failed: {}",
                                    item.destination_key()
                                ),
                            );
                            errors.push(item_error(
                                &err,
                                "verify_destination",
                                &item.destination_key(),
                            ));
                            results.push(entry(
                                &op_id,
                                item,
                                "result",
                                Some("failed"),
                                Some(&err.to_string()),
                            )?);
                            stop = true;
                        }
                    }
                    Err(err) => {
                        failed += 1;
                        errors.push(item_error(&err, "move", &item.source_key()));
                        results.push(entry(
                            &op_id,
                            item,
                            "result",
                            Some("failed"),
                            Some(&err.to_string()),
                        )?);
                        stop = true;
                    }
                }
            }
        }
        progress.inc(1);
    }
    if !results.is_empty() {
        crate::journal::append_entries_batch(library, results, true)?;
    }

    if !stop
        && !stopped
        && let Some(body) = restore_body.as_ref()
    {
        let run = crate::trash_flow::apply_restore_items_for_op(library, &plan, body, &op_id)?;
        restored = run.restored;
        failed += run.failed;
        errors.extend(run.errors);
        let _ = run.stopped;
    }
    crate::fsutil::sync_dirs(&sync_dirs)?;
    let removed_dirs = crate::empty_dirs::prune_empty_dirs_from(library.root(), &prune_parents);
    crate::journal::sync_entries(library)?;
    let undo_move_total = moved + restored;
    counts.insert("moved".into(), undo_move_total);
    counts.insert("removed_dirs".into(), removed_dirs);
    counts.insert("copied".into(), copied);
    counts.insert("linked".into(), linked);
    counts.insert("removed".into(), removed);
    counts.insert("skipped".into(), skipped);
    counts.insert("failed".into(), failed);
    counts.insert("duplicates".into(), duplicates_removed);
    counts.insert("restored".into(), restored);
    let applied_total = moved + copied + linked + removed + restored;
    let final_state = if stopped {
        "stopped"
    } else if failed > 0 {
        if applied_total > 0 {
            "partial"
        } else {
            "failed"
        }
    } else {
        "applied"
    };
    let final_revision = if applied_total > 0 {
        current_revision + 1
    } else {
        current_revision
    };
    let finished = now_rfc3339()?;
    append_operation(library, |_| {
        Ok(op_record(
            &op_id,
            "finish",
            &plan,
            final_state,
            final_revision,
            &started,
            Some(finished.clone()),
            counts.clone(),
        ))
    })?;
    if final_revision != current_revision {
        library.write_revision(final_revision)?;
    }
    let plan_status = match final_state {
        "applied" => PlanStatus::Applied,
        "partial" => PlanStatus::Partial,
        "stopped" => PlanStatus::Stopped,
        _ => PlanStatus::Failed,
    };
    set_plan_status(library, &plan.plan_id, plan_status, Some(&op_id))?;
    if plan.kind == PlanKind::Undo
        && let Some(target) = plan.undo_of.as_deref()
    {
        crate::undo_plan::mark_operation_undone(
            library,
            target,
            &plan,
            failed == 0 && moved == expected_moves && restored == expected_restore,
        )?;
    }
    Ok(ApplyReport {
        operation_id: op_id,
        plan_id: plan.plan_id,
        state: final_state.to_string(),
        applied,
        moved: moved + restored,
        copied,
        linked,
        removed,
        skipped,
        failed,
        duplicates: duplicates_removed,
        removed_dirs,
        errors,
    })
}

fn tmp_name_has_numeric_suffix(name: &str) -> bool {
    let Some(suffix) = name.rsplit(".sift-tmp-").next() else {
        return false;
    };
    let suffix = suffix.strip_prefix('.').unwrap_or(suffix);
    let suffix = suffix.split('.').next().unwrap_or("");
    !suffix.is_empty()
        && suffix
            .split('-')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

fn cleanup_temp_files(library: &Library) -> Result<()> {
    let managed = library.root();
    if !managed.is_dir() {
        return Ok(());
    }
    let mut changed_dirs = HashSet::new();
    for entry in WalkDir::new(managed)
        .follow_links(false)
        .into_iter()
        .filter_map(std::result::Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        if !fsutil::is_tmp_name(&name) || !tmp_name_has_numeric_suffix(&name) {
            continue;
        }
        match fs::remove_file(entry.path()) {
            Ok(()) => {
                if let Some(parent) = entry.path().parent() {
                    changed_dirs.insert(parent.to_path_buf());
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(err.into());
            }
        }
    }
    for dir in changed_dirs {
        fsutil::sync_dir(&dir)?;
    }
    Ok(())
}

/// Reconcile interrupted apply operations. Never removes a source file to make
/// an operation look complete.
pub fn reconcile(library: &Library) -> Result<()> {
    cleanup_temp_files(library)?;
    let operations = read_operations(library)?;
    if operations.is_empty() {
        return Ok(());
    }
    let mut latest: BTreeMap<String, OperationRecord> = BTreeMap::new();
    for record in operations {
        latest.insert(record.op_id.clone(), record);
    }
    let mut max_revision = library.read_revision()?;
    for record in latest.values() {
        max_revision = max_revision.max(record.revision);
    }
    let applying: Vec<OperationRecord> = latest
        .values()
        .filter(|record| {
            record.state == "applying"
                && !matches!(record.kind.as_str(), "clean" | "restore" | "empty_trash")
        })
        .cloned()
        .collect();
    for record in applying {
        let entries = read_entries(library)?;
        let plan = load_stored_plan(library, &record.plan_id)?;
        let results: HashSet<String> = entries
            .iter()
            .filter(|e| e.op_id == record.op_id && e.phase == "result")
            .map(|e| e.item_id.clone())
            .collect();
        let mut pending_results = Vec::new();
        for e in entries
            .iter()
            .filter(|e| e.op_id == record.op_id && e.phase == "intent")
        {
            if results.contains(&e.item_id) {
                continue;
            }
            let item = plan
                .items
                .iter()
                .find(|i| i.item_id == e.item_id)
                .ok_or_else(|| {
                    coded(
                        ErrorCode::InvalidInput,
                        "journal references missing plan item",
                    )
                })?;
            let src = item.source_abs(library.root());
            let dst = item.destination_abs(library.root());
            let check = |p: &Path| {
                fs::symlink_metadata(p)
                    .map(|m| {
                        m.file_type().is_file()
                            && m.len() == item.size
                            && mtime_ns(&m) == item.mtime_ns
                    })
                    .unwrap_or(false)
            };
            let (src_ok, dst_ok) = (check(&src), check(&dst));
            let (status, err) = if dst_ok && !src_ok {
                ("ok", None)
            } else if src_ok && !dst_ok {
                ("failed", Some("reconcile: source remains"))
            } else if src_ok && dst_ok {
                (
                    "failed",
                    Some("reconcile: source and destination both exist; left in place"),
                )
            } else {
                (
                    "failed",
                    Some("reconcile: neither source nor destination verified"),
                )
            };
            pending_results.push(entry(&record.op_id, item, "result", Some(status), err)?);
        }
        crate::journal::append_entries_batch(library, pending_results, false)?;
        let entries = read_entries(library)?;
        let mut moved = 0u64;
        let mut skipped = 0u64;
        let mut failed = 0u64;
        let mut ok_ids = HashSet::new();
        for e in entries
            .iter()
            .filter(|e| e.op_id == record.op_id && e.phase == "result")
        {
            match e.status.as_deref() {
                Some("ok") => {
                    moved += 1;
                    ok_ids.insert(e.item_id.as_str());
                }
                Some("failed") => failed += 1,
                Some(_) => skipped += 1,
                None => {}
            }
        }
        let all_moves_done = plan
            .items
            .iter()
            .filter(|item| item.action == PlanAction::Move)
            .all(|item| ok_ids.contains(item.item_id.as_str()));
        let state = if failed == 0 && all_moves_done {
            "applied"
        } else if moved > 0 {
            "partial"
        } else {
            "failed"
        };
        let revision = if moved > 0 {
            record.revision.saturating_add(1)
        } else {
            record.revision
        };
        let mut counts = BTreeMap::new();
        counts.insert("moved".into(), moved);
        counts.insert("skipped".into(), skipped);
        counts.insert("failed".into(), failed);
        crate::journal::sync_entries(library)?;
        let finished = now_rfc3339()?;
        append_operation(library, |_| {
            Ok(op_record(
                &record.op_id,
                "finish",
                &plan,
                state,
                revision,
                &record.started,
                Some(finished.clone()),
                counts.clone(),
            ))
        })?;
        max_revision = max_revision.max(revision);
        let status = match state {
            "applied" => PlanStatus::Applied,
            "partial" => PlanStatus::Partial,
            _ => PlanStatus::Failed,
        };
        if plan.kind == PlanKind::Undo
            && let Some(target) = plan.undo_of.as_deref()
        {
            crate::undo_plan::mark_operation_undone(library, target, &plan, state == "applied")?;
        }
        let mut updated = plan;
        updated.status = status;
        updated.operation_id = Some(record.op_id.clone());
        replace_plan(library, &updated)?;
    }
    // Bring finished operations' plan status and revision to their committed values.
    let operations = read_operations(library)?;
    let mut latest: BTreeMap<String, OperationRecord> = BTreeMap::new();
    for record in operations {
        latest.insert(record.op_id.clone(), record);
    }
    for record in latest.values() {
        max_revision = max_revision.max(record.revision);
    }
    for record in latest.values().filter(|r| r.record == "finish") {
        if let Ok(plan) = load_stored_plan(library, &record.plan_id)
            && plan.status == PlanStatus::Applying
        {
            let status = match record.state.as_str() {
                "applied" => PlanStatus::Applied,
                "partial" => PlanStatus::Partial,
                "failed" => PlanStatus::Failed,
                _ => PlanStatus::Partial,
            };
            set_plan_status(library, &record.plan_id, status, Some(&record.op_id))?;
        }
    }
    if max_revision > library.read_revision()? {
        library.write_revision(max_revision)?;
    }
    Ok(())
}
