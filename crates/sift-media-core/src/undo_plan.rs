use crate::paths::RelPath;
use anyhow::{Result, bail};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;

use crate::error::{ErrorCode, coded};
use crate::journal::{OperationRecord, read_entries, read_operations};
use crate::library::{Library, now_rfc3339};
use crate::plan::{PlanAction, PlanFile, PlanItem, item_id, load_stored_plan, store_new_plan};

#[cfg(unix)]
fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (fs::metadata(a), fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

#[cfg(not(unix))]
fn same_file(_a: &std::path::Path, _b: &std::path::Path) -> bool {
    false
}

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
            matches!(r.kind.as_str(), "sort" | "clean" | "materialize")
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
    if target.plan_id.is_empty() {
        return prepare_one_by_one_undo(library, &target);
    }
    if !matches!(target.kind.as_str(), "sort" | "materialize") {
        bail!(coded(
            ErrorCode::Conflict,
            format!(
                "operation {} of kind {} is not undoable",
                target.op_id, target.kind
            )
        ));
    }
    let original_plan = load_stored_plan(library, &target.plan_id)?;
    let mut completed = BTreeMap::<String, ()>::new();
    for e in read_entries(library)?
        .into_iter()
        .filter(|e| e.op_id == target.op_id && e.phase == "result")
    {
        if e.status.as_deref() == Some("ok") {
            completed.insert(e.item_id, ());
        }
    }
    if completed.is_empty() {
        bail!(coded(
            ErrorCode::Conflict,
            format!("operation {} has no completed moves to undo", target.op_id)
        ));
    }
    let target_paths: HashSet<String> = original_plan
        .items
        .iter()
        .filter(|i| completed.contains_key(&i.item_id))
        .flat_map(|i| {
            [
                i.source.as_str().to_string(),
                i.destination.as_str().to_string(),
            ]
        })
        .collect();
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
        .filter(|i| completed.contains_key(&i.item_id))
    {
        if original_plan.kind == crate::plan::PlanKind::Materialize {
            let created_rel = item.destination.clone();
            let original_rel = item.source.clone();
            let created_abs = library.to_absolute(&created_rel);
            let original_abs = library.to_absolute(&original_rel);
            let meta = fs::symlink_metadata(&created_abs).ok();
            let regular = meta.as_ref().is_some_and(|m| m.file_type().is_file());
            let link_matches = item.action == PlanAction::Link
                && regular
                && same_file(&created_abs, &original_abs);
            let copy_matches = item.action == PlanAction::Copy
                && regular
                && crate::scan::hash_file(&created_abs)
                    .map(|h| format!("blake3:{h}"))
                    .is_ok_and(|h| h == item.content_hash);
            let (action, msg) = if !regular {
                (
                    PlanAction::Blocked,
                    format!("created file is missing: {created_rel}"),
                )
            } else if item.action == PlanAction::Copy && !copy_matches {
                (
                    PlanAction::Blocked,
                    format!("created copy changed since apply: {created_rel}"),
                )
            } else if item.action == PlanAction::Link && !link_matches {
                (
                    PlanAction::Blocked,
                    format!("created link no longer matches source: {created_rel}"),
                )
            } else if item.action == PlanAction::Copy {
                (PlanAction::RemoveCopy, String::new())
            } else if item.action == PlanAction::Link {
                (PlanAction::RemoveLink, String::new())
            } else {
                (
                    PlanAction::Blocked,
                    format!("unknown materialization action for {created_rel}"),
                )
            };
            let mut item_warnings = Vec::new();
            if !msg.is_empty() {
                item_warnings.push(msg.clone());
                warnings.push(msg);
            }
            let (size, mtime_ns, current_hash) = match meta {
                Some(meta) => {
                    let mtime_ns = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_nanos().min(i64::MAX as u128) as i64)
                        .unwrap_or(0);
                    let current_hash = crate::scan::hash_file(&created_abs)
                        .map(|h| format!("blake3:{h}"))
                        .unwrap_or_else(|_| item.content_hash.clone());
                    (meta.len(), mtime_ns, current_hash)
                }
                None => (item.size, item.mtime_ns, item.content_hash.clone()),
            };
            items.push(PlanItem {
                item_id: item_id(&library_id, &created_rel, &current_hash),
                source: created_rel,
                source_scope: item.destination_scope,
                kind: item.kind.clone(),
                content_hash: current_hash,
                size,
                mtime_ns,
                capture_date: item.capture_date.clone(),
                capture_source: item.capture_source.clone(),
                capture_datetime: item.capture_datetime.clone(),
                group_id: None,
                destination: original_rel,
                destination_scope: item.source_scope,
                source_external: None,
                destination_external: None,
                action,
                reason: format!("undo.materialize.{}", target.op_id),
                warnings: item_warnings,
            });
            continue;
        }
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
    let plan = PlanFile::new_undo(&library_id, revision, &target.op_id, items, warnings)?;
    store_new_plan(library, &plan)?;
    Ok((target.op_id, plan))
}

fn prepare_one_by_one_undo(
    library: &Library,
    target: &OperationRecord,
) -> Result<(String, PlanFile)> {
    use crate::plan::{PathScope, PlanAction, PlanFile, PlanItem};
    use std::collections::HashMap;
    struct Chain {
        original: String,
        current: String,
        hash: String,
        kind: String,
    }
    let mut chains: HashMap<String, Chain> = HashMap::new();
    for e in read_entries(library)?.into_iter().filter(|e| {
        e.op_id == target.op_id && e.phase == "result" && e.status.as_deref() == Some("ok")
    }) {
        let (Some(src), Some(dst), Some(hash)) = (e.src.clone(), e.dst.clone(), e.hash.clone())
        else {
            continue;
        };
        let entry = chains.entry(e.item_id.clone()).or_insert_with(|| Chain {
            original: src.clone(),
            current: dst.clone(),
            hash: hash.clone(),
            kind: "file".into(),
        });
        entry.current = dst;
    }
    let mut items = Vec::new();
    let mut warnings = Vec::new();
    for (_id, c) in chains {
        if c.current == c.original {
            continue;
        }
        let abs_of = |s: &str| -> std::path::PathBuf {
            let p = std::path::PathBuf::from(s);
            if p.is_absolute() {
                p
            } else {
                library.root().join(p)
            }
        };
        let src_abs = abs_of(&c.current);
        let dst_abs = abs_of(&c.original);
        let src_ok = fs::metadata(&src_abs).map(|m| m.is_file()).unwrap_or(false);
        let dst_occupied = fs::symlink_metadata(&dst_abs).is_ok();
        let (action, msg) = if !src_ok {
            (
                PlanAction::Blocked,
                format!("undo source is missing: {}", c.current),
            )
        } else if dst_occupied {
            (
                PlanAction::Blocked,
                format!("original path is occupied: {}", c.original),
            )
        } else {
            (PlanAction::Move, String::new())
        };
        let meta = fs::metadata(&src_abs).ok();
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let mtime_ns = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos().min(i64::MAX as u128) as i64)
            .unwrap_or(0);
        let src_path = std::path::PathBuf::from(&c.current);
        let dst_path = std::path::PathBuf::from(&c.original);
        let (source, source_scope, source_external) = if src_path.is_absolute() {
            let name = src_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file");
            (
                RelPath::parse(name)?,
                PathScope::External,
                Some(c.current.clone()),
            )
        } else {
            (RelPath::parse(&c.current)?, PathScope::Library, None)
        };
        let (destination, destination_scope, destination_external) = if dst_path.is_absolute() {
            let name = dst_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file");
            (
                RelPath::parse(name)?,
                PathScope::External,
                Some(c.original.clone()),
            )
        } else {
            (RelPath::parse(&c.original)?, PathScope::Library, None)
        };
        let mut h = blake3::Hasher::new();
        h.update(target.op_id.as_bytes());
        h.update(b"\0");
        h.update(c.current.as_bytes());
        h.update(b"\0");
        h.update(c.hash.as_bytes());
        let iid = format!("i-{}", &h.finalize().to_hex()[..32]);
        if c.hash.is_empty() {
            warnings.push(format!("missing content hash for {}", c.current));
        }
        let mut item_warnings = Vec::new();
        if !msg.is_empty() {
            item_warnings.push(msg.clone());
            warnings.push(msg);
        }
        items.push(PlanItem {
            item_id: iid,
            source,
            source_scope,
            kind: c.kind,
            content_hash: c.hash,
            size,
            mtime_ns,
            capture_date: None,
            capture_source: None,
            capture_datetime: None,
            group_id: None,
            destination,
            destination_scope,
            source_external,
            destination_external,
            action,
            reason: format!("undo.{}", target.op_id),
            warnings: item_warnings,
        });
    }
    if items.is_empty() {
        bail!(coded(
            ErrorCode::Conflict,
            "operation has no live moves to undo"
        ));
    }
    warnings.sort();
    warnings.dedup();
    let revision = library.read_revision()?;
    let plan = PlanFile::new_undo(
        &library.meta().library_id,
        revision,
        &target.op_id,
        items,
        warnings,
    )?;
    store_new_plan(library, &plan)?;
    Ok((target.op_id.clone(), plan))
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
