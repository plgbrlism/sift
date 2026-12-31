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
    EntryRecord, OperationRecord, append_entry, append_operation, read_entries, read_operations,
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
    check_source_allowing_materialized(library, item, false)
}

fn is_materialized_path(rel: &crate::paths::RelPath) -> bool {
    let folded = rel.folded();
    (folded.starts_with("sift/tags/") && folded.len() > "sift/tags/".len())
        || (folded.starts_with("sift/groups/") && folded.len() > "sift/groups/".len())
}

fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (fs::metadata(a), fs::metadata(b)) {
            (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (a, b);
        false
    }
}

fn check_source_allowing_materialized(
    library: &Library,
    item: &PlanItem,
    allow_materialized: bool,
) -> Result<(PathBuf, fs::Metadata)> {
    let abs = item.source_abs(library.root());
    if item.source_scope == PathScope::Library {
        if is_protected(&item.source) && !(allow_materialized && is_materialized_path(&item.source))
        {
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
    let actual = crate::scan::hash_file(&abs)
        .map(|h| format!("blake3:{h}"))
        .unwrap_or_default();
    if actual != item.content_hash {
        bail!(coded(
            ErrorCode::SourceChanged,
            format!("source content changed: {}", item.source_key())
        ));
    }
    Ok((abs, meta))
}

fn check_destination_policy(plan: &PlanFile, item: &PlanItem) -> Result<()> {
    if item.destination_scope == PathScope::Library
        && is_protected(&item.destination)
        && !(matches!(plan.kind, PlanKind::Materialize | PlanKind::Undo)
            && is_materialized_path(&item.destination))
    {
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
    if !dest.starts_with(mode.tree_prefix()) {
        bail!(coded(
            ErrorCode::InvalidInput,
            format!("destination is outside {}: {dest}", mode.tree_prefix())
        ));
    }
    Ok(())
}

fn check_case_collision(dir: &Path, part: &str, key: &str) -> Result<()> {
    let folded = part.to_lowercase();
    if dir.is_dir()
        && let Ok(entries) = fs::read_dir(dir)
    {
        for entry in entries.flatten() {
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if name != part && name.to_lowercase() == folded {
                bail!(coded(
                    ErrorCode::Conflict,
                    format!("case-folded destination collision: {key} conflicts with {name}")
                ));
            }
        }
    }
    Ok(())
}

/// Check destination absence and case-folded component collisions.
fn check_destination_absent(library: &Library, item: &PlanItem) -> Result<()> {
    let abs = item.destination_abs(library.root());
    let library_scope = item.destination_scope == PathScope::Library;
    if library_scope {
        ensure_no_symlink(library.root(), &item.destination)?;
        let mut current = library.root().to_path_buf();
        let parts: Vec<&str> = item.destination.as_str().split('/').collect();
        for (index, part) in parts.iter().enumerate() {
            check_case_collision(&current, part, &item.destination_key())?;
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
        check_case_collision(parent, name, &item.destination_key())?;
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
    Copy,
    Link,
    RemoveCopy,
    RemoveLink,
    InPlace,
    Skip,
    Exclude,
}

impl Prepared {
    fn from_action(plan: &PlanFile, action: PlanAction) -> Result<Self> {
        match action {
            PlanAction::Move => Ok(Self::Move),
            PlanAction::InPlace => Ok(Self::InPlace),
            PlanAction::Skip => Ok(Self::Skip),
            PlanAction::Exclude => Ok(Self::Exclude),
            PlanAction::Copy if plan.kind == PlanKind::Materialize => Ok(Self::Copy),
            PlanAction::Link if plan.kind == PlanKind::Materialize => Ok(Self::Link),
            PlanAction::RemoveCopy if plan.kind == PlanKind::Undo => Ok(Self::RemoveCopy),
            PlanAction::RemoveLink if plan.kind == PlanKind::Undo => Ok(Self::RemoveLink),
            PlanAction::Blocked => bail!(coded(
                ErrorCode::Conflict,
                "plan contains a blocked item; refresh or edit the plan before apply"
            )),
            _ => bail!(coded(
                ErrorCode::InvalidInput,
                "plan action is not valid for this plan kind"
            )),
        }
    }
}

fn preflight(library: &Library, plan: &PlanFile) -> Result<Vec<(usize, Prepared)>> {
    let mut prepared = Vec::with_capacity(plan.items.len());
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
                check_destination_absent(library, item)?;
            }
            Prepared::Copy | Prepared::Link => {
                check_destination_policy(plan, item)?;
                check_source_allowing_materialized(library, item, true)?;
                if item.source_scope == item.destination_scope
                    && item.source_key() == item.destination_key()
                {
                    bail!(coded(
                        ErrorCode::Conflict,
                        format!("materialization source equals destination: {}", item.source)
                    ));
                }
                check_destination_absent(library, item)?;
            }
            Prepared::RemoveCopy => {
                if !is_materialized_path(&item.source) {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "undo removal is outside Tags or Groups"
                    ));
                }
                check_source_allowing_materialized(library, item, true)?;
            }
            Prepared::RemoveLink => {
                if !is_materialized_path(&item.source) {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "undo removal is outside Tags or Groups"
                    ));
                }
                let target = item.source_abs(library.root());
                let original = item.destination_abs(library.root());
                check_source_allowing_materialized(library, item, true)?;
                if !same_file(&target, &original) {
                    bail!(coded(
                        ErrorCode::Conflict,
                        format!("created link no longer matches source: {}", item.source)
                    ));
                }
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
        if matches!(
            item.action,
            PlanAction::Move | PlanAction::Copy | PlanAction::Link | PlanAction::InPlace
        ) && !sources.insert(item.source_key().to_lowercase())
        {
            bail!(coded(
                ErrorCode::Conflict,
                format!("source appears more than once in plan: {}", item.source)
            ));
        }
        if matches!(
            item.action,
            PlanAction::Move | PlanAction::Copy | PlanAction::Link
        ) && destinations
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
    if plan.kind == PlanKind::Undo && plan.restore.is_some() {
        return crate::trash_flow::apply_restore_plan(library, plan);
    }
    if plan.kind == PlanKind::Dedup {
        bail!(coded(
            ErrorCode::InvalidInput,
            "dedup plans are for review and clean planning; they do not move files"
        ));
    }
    if !matches!(
        plan.kind,
        PlanKind::Sort | PlanKind::Materialize | PlanKind::Undo
    ) {
        bail!(coded(
            ErrorCode::InvalidInput,
            "this engine applies sort, materialize, and undo plans only"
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
    let expected_moves = plan
        .items
        .iter()
        .filter(|item| item.action == PlanAction::Move)
        .count() as u64;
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

    let mut applied = 0u64;
    let mut moved = 0u64;
    let mut copied = 0u64;
    let mut linked = 0u64;
    let mut removed = 0u64;
    let mut skipped = 0u64;
    let mut failed = 0u64;
    let mut errors: Vec<ErrorRecord> = Vec::new();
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
                    errors.push(item_error(&err, "recheck", &item.source_key()));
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
                    errors.push(item_error(&err, "source_recheck", &item.source_key()));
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
                if let Err(err) = check_destination_absent(library, item) {
                    failed += 1;
                    errors.push(item_error(
                        &err,
                        "destination_recheck",
                        &item.destination_key(),
                    ));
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
                let src = item.source_abs(library.root());
                let dst = item.destination_abs(library.root());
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
                    Err(err) => {
                        failed += 1;
                        errors.push(item_error(&err, "move", &item.source_key()));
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
            Prepared::Copy | Prepared::Link => {
                let is_link = matches!(action, Prepared::Link);
                let method = if is_link { "link" } else { "copy" };
                if let Err(err) = check_source_allowing_materialized(library, item, true) {
                    failed += 1;
                    errors.push(item_error(&err, "source_recheck", &item.source_key()));
                    append_entry(library, |_| {
                        entry_kind(
                            &op_id,
                            item,
                            method,
                            "result",
                            Some("failed"),
                            Some(&err.to_string()),
                        )
                    })?;
                    stop = true;
                    continue;
                }
                if let Err(err) = check_destination_absent(library, item) {
                    failed += 1;
                    errors.push(item_error(
                        &err,
                        "destination_recheck",
                        &item.destination_key(),
                    ));
                    append_entry(library, |_| {
                        entry_kind(
                            &op_id,
                            item,
                            method,
                            "result",
                            Some("failed"),
                            Some(&err.to_string()),
                        )
                    })?;
                    stop = true;
                    continue;
                }
                append_entry(library, |_| {
                    entry_kind(&op_id, item, method, "intent", None, None)
                })?;
                let src = item.source_abs(library.root());
                let dst = item.destination_abs(library.root());
                let placed = if is_link {
                    fsutil::hard_link_no_replace(&src, &dst)
                } else {
                    fsutil::place_no_replace(&src, &dst).map(|_| ())
                };
                match placed {
                    Ok(()) => {
                        let verified = if is_link {
                            same_file(&src, &dst)
                        } else {
                            fs::symlink_metadata(&dst).is_ok()
                                && crate::scan::hash_file(&dst)
                                    .map(|h| format!("blake3:{h}"))
                                    .is_ok_and(|h| h == item.content_hash)
                        };
                        if verified {
                            if is_link {
                                linked += 1;
                            } else {
                                copied += 1;
                            }
                            applied += 1;
                            append_entry(library, |_| {
                                entry_kind(&op_id, item, method, "result", Some("ok"), None)
                            })?;
                        } else {
                            failed += 1;
                            let err = coded(
                                ErrorCode::SourceChanged,
                                format!(
                                    "materialization verification failed: {}",
                                    item.destination
                                ),
                            );
                            errors.push(item_error(
                                &err,
                                "verify_destination",
                                &item.destination_key(),
                            ));
                            append_entry(library, |_| {
                                entry_kind(
                                    &op_id,
                                    item,
                                    method,
                                    "result",
                                    Some("failed"),
                                    Some(&err.to_string()),
                                )
                            })?;
                            stop = true;
                        }
                    }
                    Err(err) => {
                        failed += 1;
                        let err = anyhow::Error::from(err);
                        errors.push(item_error(&err, method, &item.source_key()));
                        append_entry(library, |_| {
                            entry_kind(
                                &op_id,
                                item,
                                method,
                                "result",
                                Some("failed"),
                                Some(&err.to_string()),
                            )
                        })?;
                        stop = true;
                    }
                }
            }
            Prepared::RemoveCopy | Prepared::RemoveLink => {
                let is_link = matches!(action, Prepared::RemoveLink);
                let method = if is_link {
                    "remove-link"
                } else {
                    "remove-copy"
                };
                let target = item.source_abs(library.root());
                let valid = if is_link {
                    same_file(&target, &item.destination_abs(library.root()))
                } else {
                    check_source_allowing_materialized(library, item, true).is_ok()
                };
                if !valid {
                    failed += 1;
                    let err = coded(
                        ErrorCode::Conflict,
                        format!(
                            "refusing to remove changed materialized file: {}",
                            item.source
                        ),
                    );
                    errors.push(item_error(&err, method, &item.source_key()));
                    append_entry(library, |_| {
                        entry_kind(
                            &op_id,
                            item,
                            method,
                            "result",
                            Some("failed"),
                            Some(&err.to_string()),
                        )
                    })?;
                    stop = true;
                    continue;
                }
                append_entry(library, |_| {
                    entry_kind(&op_id, item, method, "intent", None, None)
                })?;
                match fs::remove_file(&target) {
                    Ok(()) => {
                        if let Some(parent) = target.parent() {
                            let _ = fsutil::sync_dir(parent);
                        }
                        removed += 1;
                        applied += 1;
                        append_entry(library, |_| {
                            entry_kind(&op_id, item, method, "result", Some("ok"), None)
                        })?;
                    }
                    Err(err) => {
                        failed += 1;
                        let err = anyhow::Error::from(err);
                        errors.push(item_error(&err, method, &item.source_key()));
                        append_entry(library, |_| {
                            entry_kind(
                                &op_id,
                                item,
                                method,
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
    counts.insert("copied".into(), copied);
    counts.insert("linked".into(), linked);
    counts.insert("removed".into(), removed);
    counts.insert("skipped".into(), skipped);
    counts.insert("failed".into(), failed);
    let applied_total = moved + copied + linked + removed;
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
            failed == 0 && moved == expected_moves,
        )?;
    }
    Ok(ApplyReport {
        operation_id: op_id,
        plan_id: plan.plan_id,
        state: final_state.to_string(),
        applied,
        moved,
        copied,
        linked,
        removed,
        skipped,
        failed,
        errors,
    })
}

fn cleanup_temp_files(library: &Library) -> Result<()> {
    let managed = library.root().join("Sift");
    if !managed.is_dir() {
        return Ok(());
    }
    let mut changed_dirs = HashSet::new();
    for entry in WalkDir::new(&managed)
        .follow_links(false)
        .into_iter()
        .filter_map(std::result::Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        if !fsutil::is_tmp_name(&name) {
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
        if record.kind == "one_by_one" || record.plan_id.is_empty() {
            let results: HashSet<String> = entries
                .iter()
                .filter(|e| e.op_id == record.op_id && e.phase == "result")
                .map(|e| e.item_id.clone())
                .collect();
            for e in entries
                .iter()
                .filter(|e| e.op_id == record.op_id && e.phase == "intent")
            {
                if results.contains(&e.item_id) {
                    continue;
                }
                let src = e.src.as_deref().unwrap_or("");
                let dst = e.dst.as_deref().unwrap_or("");
                let hash = e.hash.as_deref().unwrap_or("");
                let check = |p: &str| {
                    Path::new(p).is_file()
                        && crate::scan::hash_file(Path::new(p))
                            .map(|h| format!("blake3:{h}"))
                            .is_ok_and(|h| h == hash)
                };
                let status = if check(dst) && !check(src) {
                    "ok"
                } else {
                    "failed"
                };
                append_entry(library, |_| {
                    Ok(EntryRecord {
                        seq: 0,
                        op_id: record.op_id.clone(),
                        kind: "move".into(),
                        phase: "result".into(),
                        item_id: e.item_id.clone(),
                        path_scope: e.path_scope.clone(),
                        src: e.src.clone(),
                        dst: e.dst.clone(),
                        hash: e.hash.clone(),
                        status: Some(status.into()),
                        error: None,
                        ts: now_rfc3339()?,
                        checksum: String::new(),
                    })
                })?;
            }
            let rev = library.read_revision()?;
            append_operation(library, |_| {
                Ok(OperationRecord {
                    seq: 0,
                    op_id: record.op_id.clone(),
                    record: "finish".into(),
                    kind: record.kind.clone(),
                    mode: record.mode.clone(),
                    plan_id: String::new(),
                    plan_digest: String::new(),
                    state: "applied".into(),
                    revision: rev,
                    started: record.started.clone(),
                    finished: Some(now_rfc3339()?),
                    counts: record.counts.clone(),
                    checksum: String::new(),
                })
            })?;
            continue;
        }
        let plan = load_stored_plan(library, &record.plan_id)?;
        let results: HashSet<String> = entries
            .iter()
            .filter(|e| e.op_id == record.op_id && e.phase == "result")
            .map(|e| e.item_id.clone())
            .collect();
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
            let hash = item.content_hash.as_str();
            let check = |p: &Path| {
                p.is_file()
                    && crate::scan::hash_file(p)
                        .map(|h| format!("blake3:{h}"))
                        .is_ok_and(|h| h == hash)
            };
            let (src_ok, dst_ok) = (check(&src), check(&dst));
            let method = e.kind.as_str();
            let (status, err) = if method == "copy" || method == "link" {
                if dst_ok && src_ok {
                    ("ok", None)
                } else if src_ok {
                    (
                        "failed",
                        Some("reconcile: materialized file missing; source remains"),
                    )
                } else {
                    (
                        "failed",
                        Some("reconcile: materialized file not verified; left in place"),
                    )
                }
            } else if method == "remove-copy" || method == "remove-link" {
                if fs::symlink_metadata(&src).is_err() {
                    ("ok", None)
                } else {
                    (
                        "failed",
                        Some("reconcile: created materialization remains; left in place"),
                    )
                }
            } else if dst_ok && !src_ok {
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
