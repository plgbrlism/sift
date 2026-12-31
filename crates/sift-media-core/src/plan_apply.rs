use anyhow::{Result, bail};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use uuid::Uuid;

use crate::error::{ErrorCode, coded};
use crate::fsutil;
use crate::journal::{
    EntryRecord, OperationRecord, append_entry, append_operation, read_entries, read_operations,
};
use crate::library::{Library, now_rfc3339};
use crate::paths::{RelPath, ensure_no_symlink, is_protected};
use crate::plan::{
    PlanAction, PlanFile, PlanItem, PlanKind, PlanMode, PlanStatus, load_plan_file,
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
    pub skipped: u64,
    pub failed: u64,
    pub errors: Vec<String>,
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
    if item.source_scope != crate::plan::PathScope::Library
        || item.destination_scope != crate::plan::PathScope::Library
    {
        bail!(coded(
            ErrorCode::InvalidInput,
            "sort plans accept library-scoped paths only"
        ));
    }
    if is_protected(&item.source) || is_protected(&item.destination) {
        bail!(coded(
            ErrorCode::Conflict,
            "plan item references a protected path"
        ));
    }
    ensure_no_symlink(library.root(), &item.source)?;
    let abs = library.to_absolute(&item.source);
    let meta = fs::symlink_metadata(&abs).map_err(|_| {
        coded(
            ErrorCode::SourceMissing,
            format!("source is missing: {}", item.source),
        )
    })?;
    if !meta.file_type().is_file() || meta.file_type().is_symlink() {
        bail!(coded(
            ErrorCode::SourceChanged,
            format!("source is not a regular file: {}", item.source)
        ));
    }
    if meta.len() != item.size || mtime_ns(&meta) != item.mtime_ns {
        bail!(coded(
            ErrorCode::SourceChanged,
            format!("source metadata changed: {}", item.source)
        ));
    }
    let actual = format!("blake3:{}", crate::scan::hash_file(&abs)?);
    if actual != item.content_hash {
        bail!(coded(
            ErrorCode::SourceChanged,
            format!("source content changed: {}", item.source)
        ));
    }
    Ok((abs, meta))
}

fn check_destination_policy(plan: &PlanFile, item: &PlanItem) -> Result<()> {
    if plan.kind == PlanKind::Undo {
        return Ok(());
    }
    let dest = item.destination.as_str();
    match plan.mode {
        Some(PlanMode::DateCalendar) => {
            if !dest.starts_with("Sift/Dates/") {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    format!("date plan destination is outside Sift/Dates: {dest}")
                ));
            }
        }
        Some(PlanMode::DateSmartDays) => {
            if !dest.starts_with("Sift/Dates/SmartDays/") {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    format!("Busy days destination is outside Sift/Dates/SmartDays: {dest}")
                ));
            }
        }
        None => bail!(coded(ErrorCode::InvalidInput, "sort plan has no mode")),
    }
    Ok(())
}

/// Check destination absence and case-folded component collisions.
fn check_destination_absent(library: &Library, rel: &RelPath) -> Result<()> {
    ensure_no_symlink(library.root(), rel)?;
    let parts: Vec<&str> = rel.as_str().split('/').collect();
    let mut current = library.root().to_path_buf();
    for (index, part) in parts.iter().enumerate() {
        if !current.is_dir() {
            break;
        }
        let folded = part.to_lowercase();
        let mut exact = false;
        let mut folded_other = None;
        for entry in fs::read_dir(&current)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if name == *part {
                exact = true;
            } else if name.to_lowercase() == folded {
                folded_other = Some(name.to_string());
            }
        }
        if let Some(other) = folded_other {
            bail!(coded(
                ErrorCode::Conflict,
                format!(
                    "case-folded destination collision: {} conflicts with {}",
                    rel, other
                )
            ));
        }
        if !exact {
            break;
        }
        current.push(part);
        let meta = fs::symlink_metadata(&current)?;
        if index + 1 == parts.len() {
            bail!(coded(
                ErrorCode::Conflict,
                format!("destination already exists: {rel}")
            ));
        }
        if !meta.is_dir() {
            bail!(coded(
                ErrorCode::Conflict,
                format!("destination path component is not a directory: {rel}")
            ));
        }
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
    fn from_action(action: PlanAction) -> Result<Self> {
        match action {
            PlanAction::Move => Ok(Self::Move),
            PlanAction::InPlace => Ok(Self::InPlace),
            PlanAction::Skip => Ok(Self::Skip),
            PlanAction::Exclude => Ok(Self::Exclude),
            PlanAction::Blocked => bail!(coded(
                ErrorCode::Conflict,
                "plan contains a blocked item; refresh or edit the plan before apply"
            )),
            PlanAction::Copy => bail!(coded(
                ErrorCode::InvalidInput,
                "copy action is not supported by this engine slice"
            )),
        }
    }
}

fn preflight(library: &Library, plan: &PlanFile) -> Result<Vec<(usize, Prepared)>> {
    let mut prepared = Vec::with_capacity(plan.items.len());
    for (index, item) in plan.items.iter().enumerate() {
        let action = Prepared::from_action(item.action)?;
        match action {
            Prepared::Move => {
                check_destination_policy(plan, item)?;
                check_source(library, item)?;
                if item.source == item.destination {
                    bail!(coded(
                        ErrorCode::Conflict,
                        format!("move source equals destination: {}", item.source)
                    ));
                }
                check_destination_absent(library, &item.destination)?;
            }
            Prepared::InPlace => {
                check_destination_policy(plan, item)?;
                if item.source != item.destination {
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
        if matches!(
            item.action,
            PlanAction::Move | PlanAction::Copy | PlanAction::InPlace
        ) && !sources.insert(item.source.folded())
        {
            bail!(coded(
                ErrorCode::Conflict,
                format!("source appears more than once in plan: {}", item.source)
            ));
        }
        if matches!(item.action, PlanAction::Move | PlanAction::Copy)
            && destinations
                .insert(item.destination.folded(), index)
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
    Ok(EntryRecord {
        seq: 0,
        op_id: op_id.to_string(),
        kind: "move".to_string(),
        phase: phase.to_string(),
        item_id: item.item_id.clone(),
        path_scope: "library".to_string(),
        src: Some(item.source.as_str().to_string()),
        dst: Some(item.destination.as_str().to_string()),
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
        kind: "sort".to_string(),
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
    if !matches!(plan.kind, PlanKind::Sort | PlanKind::Undo) {
        bail!(coded(
            ErrorCode::InvalidInput,
            "this engine slice applies sort and undo plans only"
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
    let has_move = prepared
        .iter()
        .any(|(_, action)| matches!(action, Prepared::Move));
    let next_revision = if has_move {
        current_revision + 1
    } else {
        current_revision
    };
    let op_id = format!("op-{}", Uuid::new_v4().simple());
    let started = now_rfc3339()?;
    let mut counts = BTreeMap::new();
    append_operation(library, |_| {
        Ok(op_record(
            &op_id,
            "start",
            &plan,
            "applying",
            next_revision,
            &started,
            None,
            BTreeMap::new(),
        ))
    })?;
    set_plan_status(library, &plan.plan_id, PlanStatus::Applying, Some(&op_id))?;

    let mut applied = 0u64;
    let mut moved = 0u64;
    let mut skipped = 0u64;
    let mut failed = 0u64;
    let mut errors = Vec::new();
    let mut stop = false;
    let mut stopped = false;
    progress.set_phase("apply", prepared.len() as u64, "files");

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
                append_entry(library, |_| {
                    entry(&op_id, item, "result", Some("skipped"), None)
                })?;
            }
            Prepared::Exclude => {
                append_entry(library, |_| {
                    entry(&op_id, item, "result", Some("excluded"), None)
                })?;
            }
            Prepared::InPlace => {
                if let Err(err) = check_source(library, item) {
                    failed += 1;
                    errors.push(format!("{}: {err}", item.item_id));
                    append_entry(library, |_| {
                        entry(
                            &op_id,
                            item,
                            "result",
                            Some("failed"),
                            Some(&err.to_string()),
                        )
                    })?;
                    stop = true;
                } else {
                    skipped += 1;
                    append_entry(library, |_| {
                        entry(&op_id, item, "result", Some("in_place"), None)
                    })?;
                }
            }
            Prepared::Move => {
                if let Err(err) = check_source(library, item) {
                    failed += 1;
                    errors.push(format!("{}: {err}", item.id_prefix()));
                    append_entry(library, |_| {
                        entry(
                            &op_id,
                            item,
                            "result",
                            Some("failed"),
                            Some(&err.to_string()),
                        )
                    })?;
                    stop = true;
                    continue;
                }
                if let Err(err) = check_destination_absent(library, &item.destination) {
                    failed += 1;
                    errors.push(format!("{}: {err}", item.id_prefix()));
                    append_entry(library, |_| {
                        entry(
                            &op_id,
                            item,
                            "result",
                            Some("failed"),
                            Some(&err.to_string()),
                        )
                    })?;
                    stop = true;
                    continue;
                }
                append_entry(library, |_| entry(&op_id, item, "intent", None, None))?;
                let src = library.to_absolute(&item.source);
                let dst = library.to_absolute(&item.destination);
                match fsutil::move_no_replace(&src, &dst) {
                    Ok(()) => {
                        let verified = fs::symlink_metadata(&dst).is_ok()
                            && crate::scan::hash_file(&dst)
                                .map(|h| format!("blake3:{h}"))
                                .is_ok_and(|h| h == item.content_hash);
                        if verified {
                            moved += 1;
                            applied += 1;
                            append_entry(library, |_| {
                                entry(&op_id, item, "result", Some("ok"), None)
                            })?;
                        } else {
                            failed += 1;
                            let msg =
                                format!("destination verification failed: {}", item.destination);
                            errors.push(format!("{}: {msg}", item.id_prefix()));
                            append_entry(library, |_| {
                                entry(&op_id, item, "result", Some("failed"), Some(&msg))
                            })?;
                            stop = true;
                        }
                    }
                    Err(err) => {
                        failed += 1;
                        errors.push(format!("{}: {err}", item.id_prefix()));
                        append_entry(library, |_| {
                            entry(
                                &op_id,
                                item,
                                "result",
                                Some("failed"),
                                Some(&err.to_string()),
                            )
                        })?;
                        stop = true;
                    }
                }
            }
        }
        progress.inc(1);
    }

    counts.insert("moved".into(), moved);
    counts.insert("skipped".into(), skipped);
    counts.insert("failed".into(), failed);
    let final_state = if stopped {
        "stopped"
    } else if failed > 0 {
        if moved > 0 { "partial" } else { "failed" }
    } else {
        "applied"
    };
    let finished = now_rfc3339()?;
    append_operation(library, |_| {
        Ok(op_record(
            &op_id,
            "finish",
            &plan,
            final_state,
            next_revision,
            &started,
            Some(finished.clone()),
            counts.clone(),
        ))
    })?;
    library.write_revision(next_revision)?;
    let plan_status = match final_state {
        "applied" => PlanStatus::Applied,
        "partial" => PlanStatus::Partial,
        "stopped" => PlanStatus::Stopped,
        _ => PlanStatus::Failed,
    };
    set_plan_status(library, &plan.plan_id, plan_status, Some(&op_id))?;
    Ok(ApplyReport {
        operation_id: op_id,
        plan_id: plan.plan_id,
        state: final_state.to_string(),
        applied,
        moved,
        copied: 0,
        skipped,
        failed,
        errors,
    })
}

impl PlanItem {
    fn id_prefix(&self) -> &str {
        &self.item_id
    }
}

/// Reconcile interrupted apply operations. Never removes a source file to make
/// an operation look complete.
pub fn reconcile(library: &Library) -> Result<()> {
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
    for record in latest.values().filter(|r| r.state == "applying") {
        let entries = read_entries(library)?;
        let mut intents: HashSet<String> = HashSet::new();
        let mut results: HashSet<String> = HashSet::new();
        for e in entries.iter().filter(|e| e.op_id == record.op_id) {
            match e.phase.as_str() {
                "intent" => {
                    intents.insert(e.item_id.clone());
                }
                "result" => {
                    results.insert(e.item_id.clone());
                }
                _ => {}
            }
        }
        let plan = load_stored_plan(library, &record.plan_id)?;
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
            let src = library.to_absolute(&item.source);
            let dst = library.to_absolute(&item.destination);
            let hash = item.content_hash.as_str();
            let check = |p: &Path| {
                p.is_file()
                    && crate::scan::hash_file(p)
                        .map(|h| format!("blake3:{h}"))
                        .is_ok_and(|h| h == hash)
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
            append_entry(library, |_| {
                entry(&record.op_id, item, "result", Some(status), err)
            })?;
        }
        let finished = now_rfc3339()?;
        let mut counts = BTreeMap::new();
        counts.insert("failed".into(), 1);
        append_operation(library, |_| {
            Ok(op_record(
                &record.op_id,
                "finish",
                &plan,
                "partial",
                record.revision,
                &record.started,
                Some(finished.clone()),
                counts.clone(),
            ))
        })?;
        let mut updated = plan;
        updated.status = PlanStatus::Partial;
        updated.operation_id = Some(record.op_id.clone());
        replace_plan(library, &updated)?;
    }
    // Bring finished operations' plan status and revision to their committed values.
    let operations = read_operations(library)?;
    let mut latest: BTreeMap<String, OperationRecord> = BTreeMap::new();
    for record in operations {
        latest.insert(record.op_id.clone(), record);
    }
    max_revision = max_revision.max(latest.values().map(|r| r.revision).max().unwrap_or(0));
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
