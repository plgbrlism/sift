use anyhow::Result;
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::apply::{
    append_journal_line, journal_finish, journal_start, new_op_id, resolve_journal_path,
};
use crate::catalog::{Catalog, JournalEntry};
use crate::error::{ErrorCode, ErrorRecord, error_code};
use crate::fsutil;
use crate::progress::Progress;
use crate::scan::hash_file;
use crate::trash::{self, TrashCheck};

pub type UndoError = ErrorRecord;

#[derive(Debug, Serialize)]
pub struct UndoReport {
    pub applied: bool,
    pub removed: usize,
    pub restored: usize,
    pub planned_remove: usize,
    pub planned_restore: usize,
    pub skipped: usize,
    pub errors: Vec<UndoError>,
    pub elapsed_ms: u128,
}

fn is_sift_created(op: &str) -> bool {
    op.starts_with("quarantine:")
        || op.starts_with("organize:")
        || op.starts_with("cluster:")
        || op.starts_with("dates:")
}

fn is_clean(op: &str) -> bool {
    op.starts_with("clean:")
}

const UNDO_BATCH: usize = 256;

#[allow(clippy::too_many_arguments)]
fn undo_move_entries(
    cat: &mut Catalog,
    out_canon: &Path,
    state: &Path,
    entries: &[JournalEntry],
    progress: &Progress,
    dry_run: bool,
    report: &mut UndoReport,
) -> Result<()> {
    for chunk in entries.chunks(UNDO_BATCH) {
        progress.check_cancel()?;
        struct Candidate<'a> {
            entry: &'a JournalEntry,
            dst: PathBuf,
            src: PathBuf,
            op_id: String,
        }
        let mut cands: Vec<Candidate<'_>> = Vec::new();
        for entry in chunk {
            progress.inc(1);
            if entry.src.is_empty() || entry.dst.is_empty() {
                report.skipped += 1;
                continue;
            }
            let dst = resolve_journal_path(&entry.dst);
            let src = resolve_journal_path(&entry.src);
            let dst_canon = dst
                .canonicalize()
                .unwrap_or_else(|_| fsutil::resolve_existing(&dst));
            if !dst_canon.starts_with(out_canon) {
                report.errors.push(UndoError::new(
                    ErrorCode::InvalidInput,
                    "outside_out",
                    entry.dst.clone(),
                    "refusing to move path outside output root",
                ));
                continue;
            }
            if !dst.exists() {
                report.skipped += 1;
                continue;
            }
            if !dst.is_file() {
                report.errors.push(UndoError::new(
                    ErrorCode::InvalidInput,
                    "not_file",
                    entry.dst.clone(),
                    "refusing to undo move of non-file",
                ));
                continue;
            }
            if fs::symlink_metadata(&src).is_ok() {
                report.errors.push(UndoError::new(
                    ErrorCode::Conflict,
                    "restore_conflict",
                    entry.src.clone(),
                    "original path is occupied; refusing to overwrite",
                ));
                continue;
            }
            cands.push(Candidate {
                entry,
                dst,
                src,
                op_id: new_op_id(),
            });
        }
        if cands.is_empty() {
            continue;
        }
        if dry_run {
            for cand in &cands {
                if !cand.entry.hash.is_empty() {
                    match hash_file(&cand.dst) {
                        Ok(h) if h == cand.entry.hash => {}
                        Ok(_) => {
                            report.errors.push(UndoError::new(
                                ErrorCode::SourceChanged,
                                "modified",
                                cand.entry.dst.clone(),
                                "file content differs from journaled hash; refusing to move back",
                            ));
                            continue;
                        }
                        Err(e) => {
                            report.errors.push(UndoError::new(
                                error_code(&e),
                                "hash",
                                cand.entry.dst.clone(),
                                format!("{e:#}"),
                            ));
                            continue;
                        }
                    }
                }
                report.planned_restore += 1;
            }
            continue;
        }
        let dsts: Vec<String> = cands.iter().map(|c| c.entry.dst.clone()).collect();
        let srcs: Vec<String> = cands.iter().map(|c| c.entry.src.clone()).collect();
        let rows: Vec<(&str, &str, &str, &str, &str, &str)> = cands
            .iter()
            .enumerate()
            .map(|(i, c)| {
                (
                    c.op_id.as_str(),
                    "undo:move",
                    "undo",
                    dsts[i].as_str(),
                    srcs[i].as_str(),
                    c.entry.hash.as_str(),
                )
            })
            .collect();
        let ids = cat.insert_journal_intents(&rows)?;
        let mut statuses: Vec<(i64, &'static str)> = Vec::new();
        let mut path_updates: Vec<(String, String)> = Vec::new();
        let mut jsonl: Vec<(usize, &'static str)> = Vec::new();
        let mut synced: HashSet<PathBuf> = HashSet::new();
        let mut prune_dirs: Vec<PathBuf> = Vec::new();
        for (i, cand) in cands.iter().enumerate() {
            let mut hash_ok = true;
            if !cand.entry.hash.is_empty() {
                match hash_file(&cand.dst) {
                    Ok(h) if h == cand.entry.hash => {}
                    Ok(_) => {
                        hash_ok = false;
                        report.errors.push(UndoError::new(
                            ErrorCode::SourceChanged,
                            "modified",
                            cand.entry.dst.clone(),
                            "file content differs from journaled hash; refusing to move back",
                        ));
                    }
                    Err(e) => {
                        hash_ok = false;
                        report.errors.push(UndoError::new(
                            error_code(&e),
                            "hash",
                            cand.entry.dst.clone(),
                            format!("{e:#}"),
                        ));
                    }
                }
            }
            if !hash_ok {
                statuses.push((ids[i], "failed"));
                jsonl.push((i, "failed"));
                continue;
            }
            match crate::mover::move_path_preverified(
                &cand.dst,
                &cand.src,
                &cand.entry.hash,
                false,
                None,
            ) {
                Ok(_) => {
                    report.restored += 1;
                    statuses.push((cand.entry.id, "restored"));
                    statuses.push((ids[i], "ok"));
                    path_updates.push((cand.entry.dst.clone(), cand.entry.src.clone()));
                    if let Some(parent) = cand.dst.parent() {
                        synced.insert(parent.to_path_buf());
                    }
                    if let Some(parent) = cand.src.parent() {
                        synced.insert(parent.to_path_buf());
                    }
                    prune_dirs.push(cand.dst.clone());
                    jsonl.push((i, "ok"));
                }
                Err(e) => {
                    statuses.push((ids[i], "failed"));
                    report.errors.push(UndoError::new(
                        error_code(&e),
                        "restore",
                        cand.entry.dst.clone(),
                        format!("{e:#}"),
                    ));
                    jsonl.push((i, "failed"));
                }
            }
        }
        fsutil::sync_dirs(&synced)?;
        cat.commit_moves(&statuses, &path_updates)?;
        for (i, status) in jsonl {
            append_journal_line(
                state,
                &cands[i].op_id,
                "undo:move",
                "undo",
                &cands[i].entry.dst,
                &cands[i].entry.src,
                &cands[i].entry.hash,
                "",
                status,
            )?;
        }
        for dst in prune_dirs {
            let mut parent = dst.parent();
            while let Some(p) = parent {
                if p == out_canon || !p.starts_with(out_canon) {
                    break;
                }
                if fs::remove_dir(p).is_err() {
                    break;
                }
                parent = p.parent();
            }
        }
    }
    Ok(())
}

pub fn undo(
    cat: &mut Catalog,
    out: &Path,
    state: &Path,
    progress: &Progress,
) -> Result<UndoReport> {
    undo_filtered(cat, out, state, None, false, progress)
}

pub fn undo_operation(
    cat: &mut Catalog,
    out: &Path,
    state: &Path,
    op_id: &str,
    progress: &Progress,
) -> Result<UndoReport> {
    undo_filtered(cat, out, state, Some(op_id), false, progress)
}

pub fn undo_options(
    cat: &mut Catalog,
    out: &Path,
    state: &Path,
    op_id: Option<&str>,
    dry_run: bool,
    progress: &Progress,
) -> Result<UndoReport> {
    undo_filtered(cat, out, state, op_id, dry_run, progress)
}

fn undo_filtered(
    cat: &mut Catalog,
    out: &Path,
    state: &Path,
    only_op: Option<&str>,
    dry_run: bool,
    progress: &Progress,
) -> Result<UndoReport> {
    let start = Instant::now();
    progress.check_cancel()?;
    let out_canon = fsutil::resolve_existing(out);
    let entries: Vec<JournalEntry> = cat
        .journal_entries()?
        .into_iter()
        .filter(|e| only_op.is_none_or(|op_id| e.op_id == op_id))
        .collect();
    if let Some(op) = only_op
        && entries.is_empty()
    {
        return Err(crate::error::coded(
            ErrorCode::NotFound,
            format!(
                "no journal entries for operation id {op:?}; list operation ids with `sift audit --format csv`"
            ),
        ));
    }
    let total: u64 = entries
        .iter()
        .filter(|e| is_sift_created(&e.op) || is_clean(&e.op) || e.op.starts_with("move:"))
        .count() as u64;
    progress.set_phase("undo", total, "entries");
    let mut report = UndoReport {
        applied: !dry_run,
        removed: 0,
        restored: 0,
        planned_remove: 0,
        planned_restore: 0,
        skipped: 0,
        errors: Vec::new(),
        elapsed_ms: 0,
    };
    let move_entries: Vec<JournalEntry> = entries
        .iter()
        .filter(|e| e.op.starts_with("move:"))
        .cloned()
        .collect();
    undo_move_entries(
        cat,
        &out_canon,
        state,
        &move_entries,
        progress,
        dry_run,
        &mut report,
    )?;
    for entry in entries {
        progress.check_cancel()?;
        if entry.op.starts_with("move:") {
            continue;
        }
        if is_clean(&entry.op) {
            progress.inc(1);
            if entry.src.is_empty() || entry.dst.is_empty() {
                report.skipped += 1;
                continue;
            }
            let original = resolve_journal_path(&entry.src);
            if original.exists() {
                match hash_file(&original) {
                    Ok(h) if h == entry.hash => {
                        report.skipped += 1;
                        if !dry_run {
                            cat.set_journal_status(entry.id, "restored")?;
                        }
                    }
                    _ => report.errors.push(UndoError::new(
                        ErrorCode::Conflict,
                        "restore_conflict",
                        entry.src.clone(),
                        "original path is occupied by a different file; refusing to overwrite",
                    )),
                }
                continue;
            }
            match trash::check_trashed(&entry.dst, &entry.meta) {
                Ok(TrashCheck::Missing) => {
                    report.skipped += 1;
                    continue;
                }
                Ok(TrashCheck::PresentHash(h)) if h != entry.hash => {
                    report.errors.push(UndoError::new(
                        ErrorCode::SourceChanged,
                        "modified",
                        entry.dst.clone(),
                        "trashed file content differs from journaled hash",
                    ));
                    continue;
                }
                Ok(_) => {}
                Err(e) => {
                    report.errors.push(UndoError::new(
                        error_code(&e),
                        "trash_check",
                        entry.dst.clone(),
                        format!("{e:#}"),
                    ));
                    continue;
                }
            }
            if dry_run {
                report.planned_restore += 1;
                continue;
            }
            let (jid, op_id) = match journal_start(cat, "undo", &entry.dst, &entry.src, &entry.hash)
            {
                Ok(v) => v,
                Err(e) => {
                    report.errors.push(UndoError::new(
                        error_code(&e),
                        "journal_intent",
                        entry.dst.clone(),
                        format!("{e:#}"),
                    ));
                    continue;
                }
            };
            match trash::restore_to(&entry.dst, &entry.meta, &original) {
                Ok(()) => match hash_file(&original) {
                    Ok(h) if h == entry.hash => {
                        report.restored += 1;
                        cat.set_journal_status(entry.id, "restored")?;
                        if let Err(e) = journal_finish(
                            cat,
                            state,
                            jid,
                            &op_id,
                            "undo",
                            "undo",
                            &entry.dst,
                            &entry.src,
                            &entry.hash,
                            "ok",
                        ) {
                            report.errors.push(UndoError::new(
                                error_code(&e),
                                "journal_finish",
                                entry.src.clone(),
                                format!("{e:#}"),
                            ));
                        }
                    }
                    Ok(_) => {
                        let _ = journal_finish(
                            cat,
                            state,
                            jid,
                            &op_id,
                            "undo",
                            "undo",
                            &entry.dst,
                            &entry.src,
                            &entry.hash,
                            "failed",
                        );
                        report.errors.push(UndoError::new(
                            ErrorCode::Internal,
                            "hash_after_restore",
                            entry.src.clone(),
                            "restored file content differs from journaled hash",
                        ));
                    }
                    Err(e) => {
                        let _ = journal_finish(
                            cat,
                            state,
                            jid,
                            &op_id,
                            "undo",
                            "undo",
                            &entry.dst,
                            &entry.src,
                            &entry.hash,
                            "failed",
                        );
                        report.errors.push(UndoError::new(
                            error_code(&e),
                            "hash_after_restore",
                            entry.src.clone(),
                            format!("{e:#}"),
                        ));
                    }
                },
                Err(e) => {
                    let _ = journal_finish(
                        cat,
                        state,
                        jid,
                        &op_id,
                        "undo",
                        "undo",
                        &entry.dst,
                        &entry.src,
                        &entry.hash,
                        "failed",
                    );
                    report.errors.push(UndoError::new(
                        error_code(&e),
                        "restore",
                        entry.src.clone(),
                        format!("{e:#}"),
                    ));
                }
            }
            continue;
        }
        if !is_sift_created(&entry.op) {
            continue;
        }
        progress.inc(1);
        if entry.dst.is_empty() {
            continue;
        }
        let resolved = resolve_journal_path(&entry.dst);
        let resolved_canon = resolved
            .canonicalize()
            .unwrap_or_else(|_| fsutil::resolve_existing(&resolved));
        if !resolved_canon.starts_with(&out_canon) {
            report.errors.push(UndoError::new(
                ErrorCode::InvalidInput,
                "outside_out",
                entry.dst.clone(),
                "refusing to remove path outside output root",
            ));
            continue;
        }
        if !resolved.exists() {
            report.skipped += 1;
            continue;
        }
        if !resolved.is_file() {
            report.errors.push(UndoError::new(
                ErrorCode::InvalidInput,
                "not_file",
                entry.dst.clone(),
                "refusing to remove non-file",
            ));
            continue;
        }
        if !entry.src.is_empty() {
            let src_canon = Path::new(&entry.src)
                .canonicalize()
                .unwrap_or_else(|_| fsutil::resolve_existing(Path::new(&entry.src)));
            if src_canon == resolved_canon {
                report.errors.push(UndoError::new(
                    ErrorCode::InvalidInput,
                    "same_as_source",
                    entry.dst.clone(),
                    "refusing to remove original source",
                ));
                continue;
            }
        }
        // Content check: a file changed or recreated by the user since sift
        // placed it must never be removed.
        if !entry.hash.is_empty() {
            match hash_file(&resolved) {
                Ok(h) if h == entry.hash => {}
                Ok(_) => {
                    report.errors.push(UndoError::new(
                        ErrorCode::SourceChanged,
                        "modified",
                        entry.dst.clone(),
                        "file content differs from journaled hash; refusing to remove",
                    ));
                    continue;
                }
                Err(e) => {
                    report.errors.push(UndoError::new(
                        error_code(&e),
                        "hash",
                        entry.dst.clone(),
                        format!("{e:#}"),
                    ));
                    continue;
                }
            }
        }
        if dry_run {
            report.planned_remove += 1;
            continue;
        }
        let (jid, op_id) = match journal_start(cat, "undo", "", &entry.dst, &entry.hash) {
            Ok(v) => v,
            Err(e) => {
                report.errors.push(UndoError::new(
                    error_code(&e),
                    "journal_intent",
                    entry.dst.clone(),
                    format!("{e:#}"),
                ));
                continue;
            }
        };
        match fs::remove_file(&resolved) {
            Ok(()) => {
                report.removed += 1;
                if let Err(e) = journal_finish(
                    cat,
                    state,
                    jid,
                    &op_id,
                    "undo",
                    "undo",
                    "",
                    &entry.dst,
                    &entry.hash,
                    "ok",
                ) {
                    report.errors.push(UndoError::new(
                        error_code(&e),
                        "journal_finish",
                        entry.dst.clone(),
                        format!("{e:#}"),
                    ));
                }
                let mut parent = resolved.parent();
                while let Some(p) = parent {
                    if p == out_canon || !p.starts_with(&out_canon) {
                        break;
                    }
                    if fs::remove_dir(p).is_err() {
                        break;
                    }
                    parent = p.parent();
                }
            }
            Err(e) => {
                let _ = journal_finish(
                    cat,
                    state,
                    jid,
                    &op_id,
                    "undo",
                    "undo",
                    "",
                    &entry.dst,
                    &entry.hash,
                    "failed",
                );
                report.errors.push(UndoError::new(
                    ErrorCode::from_io(&e),
                    "remove",
                    entry.dst.clone(),
                    format!("{e:#}"),
                ));
            }
        }
    }
    report.elapsed_ms = start.elapsed().as_millis();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apply;
    use crate::dedup;
    use crate::scan::scan;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmpdir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sift-undo-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn setup(dir: &Path) -> (PathBuf, PathBuf, Catalog, apply::ApplyReport) {
        let root = dir.join("root");
        let out = dir.join("out");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.jpg"), b"same").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        fs::write(root.join("b.jpg"), b"same").unwrap();
        let mut cat = Catalog::open(&out.join(".sift").join("catalog.sqlite")).unwrap();
        let pg = crate::progress::Progress::noop();
        scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
        let plan = dedup::plan(&mut cat, &["exact".to_string()], &dir.join("frames"), &pg).unwrap();
        let r = apply::apply(&mut cat, &plan, &out, &out, &pg).unwrap();
        assert_eq!(r.placed, 1);
        (root, out, cat, r)
    }

    #[test]
    fn undo_restores_staged_duplicate_move() {
        let dir = tmpdir("undo");
        let (root, out, mut cat, r) = setup(&dir);
        let dst = r.items[0].dst.clone();
        assert!(Path::new(&dst).exists());
        let pg = crate::progress::Progress::noop();
        let u = undo(&mut cat, &out, &out, &pg).unwrap();
        assert_eq!(u.restored, 1);
        assert_eq!(u.errors.len(), 0);
        assert!(!Path::new(&dst).exists());
        assert!(root.join("a.jpg").exists());
        assert!(root.join("b.jpg").exists());
        let u2 = undo(&mut cat, &out, &out, &pg).unwrap();
        assert_eq!(u2.removed, 0);
        assert_eq!(u2.skipped, 0);
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn undo_refuses_replaced_file() {
        let dir = tmpdir("replaced");
        let (_root, out, mut cat, r) = setup(&dir);
        let dst = r.items[0].dst.clone();
        // User replaces sift copy with their own data at the same path.
        fs::write(&dst, b"user-own-data").unwrap();
        let pg = crate::progress::Progress::noop();
        let u = undo(&mut cat, &out, &out, &pg).unwrap();
        assert_eq!(u.removed, 0);
        assert_eq!(u.errors.len(), 1);
        assert_eq!(u.errors[0].stage, "modified");
        assert_eq!(fs::read(&dst).unwrap(), b"user-own-data");
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn undo_move_refuses_occupied_source_path() {
        let dir = tmpdir("recreated");
        let (root, out, mut cat, r) = setup(&dir);
        let dst = r.items[0].dst.clone();
        let source = root.join("b.jpg");
        assert!(!source.exists());
        fs::write(&source, b"new-user-file").unwrap();
        let pg = crate::progress::Progress::noop();
        let u = undo(&mut cat, &out, &out, &pg).unwrap();
        assert_eq!(u.restored, 0);
        assert_eq!(u.errors.len(), 1);
        assert_eq!(u.errors[0].stage, "restore_conflict");
        assert_eq!(fs::read(&source).unwrap(), b"new-user-file");
        assert!(Path::new(&dst).exists(), "staged duplicate must remain");
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn undo_dry_run_previews_sift_created_removal_without_deleting() {
        let dir = tmpdir("dryrun-remove");
        let out = dir.join("out");
        let state = dir.join("state");
        let dst = out.join("Dates").join("2024-01").join("a.jpg");
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        fs::write(&dst, b"created-by-sift").unwrap();
        let mut cat = Catalog::open(&state.join("catalog.sqlite")).unwrap();
        let hash = crate::scan::hash_file(&dst).unwrap();
        cat.insert_journal(
            "op-del",
            "dates:2024-01",
            &root_path(&dir).to_string_lossy(),
            &dst.to_string_lossy(),
            &hash,
            "ok",
        )
        .unwrap();
        let pg = crate::progress::Progress::noop();
        let dry = undo_options(&mut cat, &out, &state, None, true, &pg).unwrap();
        assert!(!dry.applied);
        assert_eq!(dry.planned_remove, 1);
        assert_eq!(dry.removed, 0);
        assert!(dst.exists());
        let act = undo_options(&mut cat, &out, &state, None, false, &pg).unwrap();
        assert!(act.applied);
        assert_eq!(act.removed, 1);
        assert!(!dst.exists());
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    fn root_path(dir: &Path) -> PathBuf {
        dir.join("root")
    }
}
