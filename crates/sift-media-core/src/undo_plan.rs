use anyhow::{Result, bail};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;

use crate::error::{ErrorCode, coded};
use crate::journal::{OperationRecord, read_entries, read_operations};
use crate::library::{Library, now_rfc3339};
use crate::plan::{PlanAction, PlanFile, PlanItem, item_id, load_stored_plan, store_new_plan};

fn latest_operations(
    library: &Library,
) -> Result<(BTreeMap<String, OperationRecord>, BTreeMap<String, u64>)> {
    let records = read_operations(library)?;
    let mut latest = BTreeMap::new();
    let mut started = BTreeMap::new();
    for record in records {
        if record.record == "start" {
            started.entry(record.op_id.clone()).or_insert(record.seq);
        }
        latest.insert(record.op_id.clone(), record);
    }
    Ok((latest, started))
}

fn choose_operation(library: &Library) -> Result<OperationRecord> {
    let (latest, started) = latest_operations(library)?;
    latest
        .into_values()
        .filter(|r| {
            matches!(r.kind.as_str(), "sort" | "clean")
                && matches!(
                    r.state.as_str(),
                    "applied" | "partial" | "failed" | "stopped" | "partially_undone"
                )
        })
        .max_by_key(|r| started.get(&r.op_id).copied().unwrap_or(r.seq))
        .ok_or_else(|| coded(ErrorCode::NotFound, "no undoable operation found"))
}

fn blockers(
    library: &Library,
    target: &OperationRecord,
    target_paths: &HashSet<String>,
) -> Result<Vec<String>> {
    let (_, started) = latest_operations(library)?;
    let target_start = started.get(&target.op_id).copied().unwrap_or(0);
    let entries = read_entries(library)?;
    let mut newer_ops = HashSet::new();
    for (op, seq) in &started {
        if op != &target.op_id && *seq > target_start {
            newer_ops.insert(op.as_str());
        }
    }
    let mut blocked_by = HashSet::new();
    for e in entries {
        if !newer_ops.contains(e.op_id.as_str()) {
            continue;
        }
        if e.src.as_deref().is_some_and(|p| target_paths.contains(p))
            || e.dst.as_deref().is_some_and(|p| target_paths.contains(p))
        {
            blocked_by.insert(e.op_id);
        }
    }
    let mut list: Vec<String> = blocked_by.into_iter().collect();
    list.sort();
    Ok(list)
}

pub fn prepare_undo(library: &Library, operation: Option<&str>) -> Result<(String, PlanFile)> {
    let target = match operation {
        Some(op) => {
            let (latest, _) = latest_operations(library)?;
            latest
                .get(op)
                .cloned()
                .ok_or_else(|| coded(ErrorCode::NotFound, format!("operation {op} not found")))?
        }
        None => choose_operation(library)?,
    };
    if matches!(target.state.as_str(), "undone" | "applying") {
        bail!(coded(
            ErrorCode::Conflict,
            format!(
                "operation {} is {}, not undoable",
                target.op_id, target.state
            )
        ));
    }
    if !matches!(
        target.state.as_str(),
        "applied" | "partial" | "failed" | "stopped" | "partially_undone"
    ) {
        bail!(coded(
            ErrorCode::Conflict,
            format!(
                "operation {} has state {}, not undoable",
                target.op_id, target.state
            )
        ));
    }
    if target.kind == "empty_trash" {
        bail!(coded(
            ErrorCode::Conflict,
            "empty trash is permanent and cannot be undone"
        ));
    }
    if target.kind == "restore" {
        bail!(coded(
            ErrorCode::Conflict,
            "undo of a trash restore is not supported in this slice"
        ));
    }
    if target.kind == "clean" {
        let plan = crate::trash_flow::prepare_clean_undo(library, &target)?;
        return Ok((target.op_id, plan));
    }
    if !matches!(target.kind.as_str(), "sort") {
        bail!(coded(
            ErrorCode::Conflict,
            format!(
                "operation {} of kind {} is not undoable",
                target.op_id, target.kind
            )
        ));
    }
    let original_plan = load_stored_plan(library, &target.plan_id)?;
    let entries = read_entries(library)?;
    let mut completed = BTreeMap::<String, ()>::new();
    let mut clean_completed: HashSet<String> = HashSet::new();
    for e in entries
        .iter()
        .filter(|e| e.op_id == target.op_id && e.phase == "result")
    {
        if e.status.as_deref() == Some("ok") {
            completed.insert(e.item_id.clone(), ());
            if e.kind == "clean" {
                clean_completed.insert(e.item_id.clone());
            }
        }
    }
    if completed.is_empty() {
        bail!(coded(
            ErrorCode::Conflict,
            format!("operation {} has no completed moves to undo", target.op_id)
        ));
    }
    let mut target_paths: HashSet<String> = original_plan
        .items
        .iter()
        .filter(|i| completed.contains_key(&i.item_id) && i.action == PlanAction::Move)
        .flat_map(|i| {
            [
                i.source.as_str().to_string(),
                i.destination.as_str().to_string(),
            ]
        })
        .collect();
    if let Some(clean) = original_plan.clean.as_ref() {
        for clean_item in &clean.items {
            if clean_completed.contains(&clean_item.item_id) {
                target_paths.insert(clean_item.source.as_str().to_string());
                target_paths.insert(clean_item.trash_path.as_str().to_string());
            }
        }
    }
    let blocked_by = blockers(library, &target, &target_paths)?;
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
    let library_id = library.meta().library_id.clone();
    for item in original_plan
        .items
        .iter()
        .filter(|i| completed.contains_key(&i.item_id) && i.action == PlanAction::Move)
    {
        let src_rel = item.destination.clone();
        let dst_rel = item.source.clone();
        let src_abs = library.to_absolute(&src_rel);
        let dst_abs = library.to_absolute(&dst_rel);
        let src_ok = src_abs.is_file()
            && fs::symlink_metadata(&src_abs)
                .map(|m| m.file_type().is_file())
                .unwrap_or(false);
        let dst_occupied = fs::symlink_metadata(&dst_abs).is_ok();
        let (action, msg) = if !src_ok {
            (
                PlanAction::Blocked,
                format!("undo source is missing: {}", src_rel),
            )
        } else if dst_occupied {
            (
                PlanAction::Blocked,
                format!("original path is occupied: {}", dst_rel),
            )
        } else {
            (PlanAction::Move, String::new())
        };
        let mut item_warnings = Vec::new();
        if !msg.is_empty() {
            item_warnings.push(msg.clone());
            warnings.push(msg);
        }
        items.push(PlanItem {
            item_id: item_id(&library_id, &src_rel, &item.content_hash),
            source: src_rel,
            source_scope: item.destination_scope,
            kind: item.kind.clone(),
            content_hash: item.content_hash.clone(),
            size: item.size,
            mtime_ns: item.mtime_ns,
            capture_date: item.capture_date.clone(),
            capture_source: item.capture_source.clone(),
            capture_datetime: item.capture_datetime.clone(),
            group_id: None,
            destination: dst_rel,
            destination_scope: item.source_scope,
            source_external: None,
            destination_external: None,
            action,
            reason: format!("undo.{}", target.op_id),
            warnings: item_warnings,
        });
    }
    let mut new_ids = HashMap::new();
    for i in &mut items {
        if let Some(existing) = new_ids.get(&i.item_id) {
            let _: &String = existing;
            bail!(coded(
                ErrorCode::Internal,
                "undo plan item id collision; operation moves overlap"
            ));
        }
        new_ids.insert(i.item_id.clone(), i.source.as_str().to_string());
    }
    warnings.sort();
    warnings.dedup();
    let revision = library.read_revision()?;
    let mut plan = PlanFile::new_undo(&library_id, revision, &target.op_id, items, warnings)?;
    if original_plan.exact_cleanup_active() && !clean_completed.is_empty() {
        let restore_plan = crate::trash_flow::build_clean_undo_plan(library, &target)?;
        plan.restore = restore_plan.restore;
        plan.warnings.extend(restore_plan.warnings);
        plan.warnings.sort();
        plan.warnings.dedup();
        plan.seal()?;
        plan.validate_shape()?;
    }
    store_new_plan(library, &plan)?;
    Ok((target.op_id, plan))
}

pub fn mark_operation_undone(
    library: &Library,
    operation: &str,
    undo_plan: &PlanFile,
    all_restored: bool,
) -> Result<()> {
    let (latest, _) = latest_operations(library)?;
    let Some(previous) = latest.get(operation) else {
        return Ok(());
    };
    let state = if all_restored {
        "undone"
    } else {
        "partially_undone"
    };
    let revision = library.read_revision()?;
    crate::journal::append_operation(library, |_| {
        Ok(OperationRecord {
            seq: 0,
            op_id: operation.to_string(),
            record: "finish".into(),
            kind: previous.kind.clone(),
            mode: previous.mode.clone(),
            plan_id: previous.plan_id.clone(),
            plan_digest: previous.plan_digest.clone(),
            state: state.into(),
            revision,
            started: previous.started.clone(),
            finished: Some(now_rfc3339()?),
            counts: previous.counts.clone(),
            checksum: String::new(),
        })
    })?;
    let _ = undo_plan;
    Ok(())
}
