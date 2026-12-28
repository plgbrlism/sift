#![allow(non_upper_case_globals)]
use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::catalog::Catalog;
use crate::dedup::{self, Plan};
use crate::error::{ErrorCode, ErrorRecord};
use crate::fsutil;
use crate::mover::{self, MoveRequest};
use crate::progress::Progress;
use crate::review;
use crate::scan::hash_file;

static OP_SEQ: AtomicU64 = AtomicU64::new(0);

pub type ApplyError = ErrorRecord;

#[derive(Debug, Serialize)]
pub struct Item {
    pub kind: String,
    pub src: String,
    pub dst: String,
    pub action: String,
    pub status: String,
}

#[derive(Debug, Default, Serialize)]
pub struct ApplyReport {
    pub applied: bool,
    pub groups: usize,
    pub copies: usize,
    pub placed: usize,
    pub skipped: usize,
    pub conflicts: usize,
    pub hardlinked: usize,
    pub copied: usize,
    pub bytes: i64,
    pub items: Vec<Item>,
    pub errors: Vec<ApplyError>,
}

#[derive(Serialize)]
struct JournalLine<'a> {
    ts: u64,
    op_id: &'a str,
    op: &'a str,
    kind: &'a str,
    src: &'a str,
    dst: &'a str,
    hash: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    meta: &'a str,
    status: &'a str,
}

fn root_label(roots: &[(String, String)], root_path: &str, id: &str) -> String {
    let name = Path::new(root_path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "root".into());
    let sanitized: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let same: usize = roots
        .iter()
        .filter(|(_, path)| {
            Path::new(path)
                .file_name()
                .map(|n| n.to_string_lossy() == name.as_str())
                .unwrap_or(false)
        })
        .count();
    if same > 1 {
        let suffix: String = id.chars().take(6).collect();
        format!("{sanitized}-{suffix}")
    } else {
        sanitized
    }
}

pub(crate) fn locate(roots: &[(String, String)], src: &str) -> Option<(String, PathBuf)> {
    let p = Path::new(src);
    let resolved = fsutil::resolve_existing(p);
    let mut best: Option<(usize, &str, &str, PathBuf)> = None;
    for (id, root) in roots {
        let rp = Path::new(root);
        let rel = p
            .strip_prefix(rp)
            .ok()
            .map(Path::to_path_buf)
            .or_else(|| resolved.strip_prefix(rp).ok().map(Path::to_path_buf));
        if let Some(rel) = rel {
            let len = rp.as_os_str().len();
            if best.as_ref().is_none_or(|(l, _, _, _)| len > *l) {
                best = Some((len, id.as_str(), root.as_str(), rel));
            }
        }
    }
    best.map(|(_, id, root, rel)| (root_label(roots, root, id), rel))
}

/// Place copy/hardlink without ever replacing an existing destination.
pub(crate) fn place(src: &Path, dst: &Path) -> Result<&'static str> {
    fsutil::place_no_replace(src, dst)
}

pub(crate) fn resolve_journal_path(raw: &str) -> PathBuf {
    let p = PathBuf::from(raw);
    if p.is_absolute() {
        p
    } else {
        std::env::current_dir().map(|cwd| cwd.join(&p)).unwrap_or(p)
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn append_jsonl(path: &Path, line: &impl Serialize) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(f, "{}", serde_json::to_string(line)?)?;
    Ok(())
}

pub(crate) fn new_op_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = OP_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{}-{nanos}-{seq}", std::process::id())
}

/// Durable intent row written and committed before any file is placed.
pub(crate) fn journal_start(
    cat: &mut Catalog,
    op: &str,
    src: &str,
    dst: &str,
    hash: &str,
) -> Result<(i64, String)> {
    let op_id = new_op_id();
    let id = cat.insert_journal(&op_id, op, src, dst, hash, "intent")?;
    Ok((id, op_id))
}

/// Journals an intent under a caller-owned operation id.
pub(crate) fn journal_start_with_op_id(
    cat: &mut Catalog,
    op_id: &str,
    op: &str,
    src: &str,
    dst: &str,
    hash: &str,
) -> Result<i64> {
    cat.insert_journal(op_id, op, src, dst, hash, "intent")
}

fn debug_failpoint() -> Option<String> {
    #[cfg(debug_assertions)]
    {
        std::env::var("SIFT_TEST_FAILPOINT")
            .ok()
            .filter(|s| !s.is_empty())
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

/// Mark the intent row ok/failed and append the audit line.
#[allow(clippy::too_many_arguments)]
pub(crate) fn journal_finish(
    cat: &mut Catalog,
    state: &Path,
    id: i64,
    op_id: &str,
    op: &str,
    kind: &str,
    src: &str,
    dst: &str,
    hash: &str,
    status: &str,
) -> Result<()> {
    cat.finish_journal(id, kind, status)?;
    append_journal_line(state, op_id, op, kind, src, dst, hash, "", status)
}

/// Finish a clean journal entry, recording the trash location/meta atomically with status.
#[allow(clippy::too_many_arguments)]
pub(crate) fn journal_finish_clean(
    cat: &mut Catalog,
    state: &Path,
    id: i64,
    op_id: &str,
    op: &str,
    kind: &str,
    src: &str,
    dst: &str,
    meta: &str,
    hash: &str,
    status: &str,
) -> Result<()> {
    cat.update_journal(id, Some(dst), Some(meta), kind, status)?;
    append_journal_line(state, op_id, op, kind, src, dst, hash, meta, status)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn append_journal_line(
    state: &Path,
    op_id: &str,
    op: &str,
    kind: &str,
    src: &str,
    dst: &str,
    hash: &str,
    meta: &str,
    status: &str,
) -> Result<()> {
    if debug_failpoint().as_deref() == Some("journal_before_jsonl") {
        bail!("simulated crash before jsonl append");
    }
    let journal_path = state.join("manifests").join("journal.jsonl");
    append_jsonl(
        &journal_path,
        &JournalLine {
            ts: now_secs(),
            op_id,
            op,
            kind,
            src,
            dst,
            hash,
            meta,
            status,
        },
    )?;
    Ok(())
}

#[derive(Debug, Default, Serialize)]
pub struct JournalSyncReport {
    pub lines: usize,
    pub repaired: bool,
}

fn derived_kind(op: &str) -> &str {
    if op == "undo" || op == "undo:move" {
        "undo"
    } else if let Some(rest) = op.strip_prefix("organize:") {
        rest
    } else if op.starts_with("cluster:") {
        "cluster"
    } else if op.starts_with("clean:") {
        "clean"
    } else if let Some(rest) = op.strip_prefix("move:staging:") {
        rest
    } else if let Some(rest) = op.strip_prefix("move:dates:") {
        rest
    } else {
        op.strip_prefix("quarantine:").unwrap_or_default()
    }
}

/// Rebuild `journal.jsonl` from SQLite when it differs. SQLite journal is the
/// source of truth, so crashes between DB commit and JSONL append self-heal.
pub fn repair_journal_jsonl(cat: &Catalog, state: &Path) -> Result<JournalSyncReport> {
    let path = state.join("manifests").join("journal.jsonl");
    let records = cat.journal_records()?;
    let mut expected = String::new();
    for rec in &records {
        let kind = if rec.kind.is_empty() {
            derived_kind(&rec.op)
        } else {
            rec.kind.as_str()
        };
        let line = JournalLine {
            ts: rec.ts_epoch.max(0) as u64,
            op_id: &rec.op_id,
            op: &rec.op,
            kind,
            src: &rec.src,
            dst: &rec.dst,
            hash: &rec.hash,
            meta: &rec.meta,
            status: &rec.status,
        };
        expected.push_str(&serde_json::to_string(&line)?);
        expected.push('\n');
    }
    let existing = fs::read(&path).ok();
    if existing.as_deref() == Some(expected.as_bytes()) {
        return Ok(JournalSyncReport {
            lines: records.len(),
            repaired: false,
        });
    }
    if expected.is_empty() {
        if path.exists() {
            fs::remove_file(&path)
                .with_context(|| format!("remove stale journal {}", path.display()))?;
            if let Some(parent) = path.parent() {
                fsutil::sync_dir(parent)?;
            }
        }
    } else {
        fsutil::atomic_write(&path, expected.as_bytes())?;
    }
    Ok(JournalSyncReport {
        lines: records.len(),
        repaired: true,
    })
}

#[derive(Debug, Default, Serialize)]
pub struct ReconcileReport {
    pub adopted: usize,
    pub failed: usize,
    pub tmp_removed: usize,
    pub errors: Vec<String>,
}

/// Startup recovery: settle journal intents left by a crash and remove orphan
/// temp files. Never deletes user files.
pub fn reconcile(cat: &mut Catalog, out: &Path) -> Result<ReconcileReport> {
    reconcile_with_outs(cat, &[out.to_path_buf()])
}

pub fn reconcile_with_outs(cat: &mut Catalog, outs: &[PathBuf]) -> Result<ReconcileReport> {
    let mut report = ReconcileReport::default();
    let outs_canon: Vec<PathBuf> = outs.iter().map(|o| fsutil::resolve_existing(o)).collect();
    let in_outs = |path: &Path| outs_canon.iter().any(|o| path.starts_with(o));
    for entry in cat.journal_intents()? {
        if entry.op.starts_with("clean:") {
            let src = resolve_journal_path(&entry.src);
            if src.exists() {
                cat.set_journal_status(entry.id, "failed")?;
                report.failed += 1;
                continue;
            }
            match crate::trash::rollback_unfinished(&src, &entry.hash) {
                Ok(Some(())) => {
                    cat.set_journal_status(entry.id, "failed")?;
                    report.failed += 1;
                    report
                        .errors
                        .push(format!("rolled back unfinished clean of {}", entry.src));
                }
                Ok(None) => {
                    cat.set_journal_status(entry.id, "failed")?;
                    report.failed += 1;
                    report.errors.push(format!(
                        "unfinished clean of {}; file may still be in trash",
                        entry.src
                    ));
                }
                Err(e) => {
                    cat.set_journal_status(entry.id, "failed")?;
                    report.failed += 1;
                    report
                        .errors
                        .push(format!("unfinished clean rollback of {}: {e:#}", entry.src));
                }
            }
            continue;
        }
        if entry.op == "undo:move" {
            if entry.src.is_empty() || entry.dst.is_empty() {
                cat.set_journal_status(entry.id, "failed")?;
                report.failed += 1;
                continue;
            }
            let old_dst = resolve_journal_path(&entry.src);
            let original = resolve_journal_path(&entry.dst);
            let original_ok = fs::symlink_metadata(&original)
                .map(|m| m.file_type().is_file() && !m.file_type().is_symlink())
                .unwrap_or(false)
                && hash_file(&original)
                    .map(|h| h == entry.hash)
                    .unwrap_or(false);
            if original_ok && !old_dst.exists() {
                cat.rename_file_path(&entry.src, &entry.dst)?;
                cat.mark_move_entries_restored(&entry.src)?;
                cat.set_journal_status(entry.id, "ok")?;
                report.adopted += 1;
            } else {
                cat.set_journal_status(entry.id, "failed")?;
                report.failed += 1;
            }
            continue;
        }
        if entry.op.starts_with("move:") {
            if entry.src.is_empty() || entry.dst.is_empty() {
                cat.set_journal_status(entry.id, "failed")?;
                report.failed += 1;
                continue;
            }
            let src = resolve_journal_path(&entry.src);
            let dst = resolve_journal_path(&entry.dst);
            let dst_canon = fsutil::resolve_existing(&dst);
            let dst_meta = fs::symlink_metadata(&dst).ok();
            let dst_ok = dst_meta
                .as_ref()
                .is_some_and(|m| m.file_type().is_file() && !m.file_type().is_symlink())
                && in_outs(&dst_canon)
                && hash_file(&dst).map(|h| h == entry.hash).unwrap_or(false);
            if !dst_ok {
                cat.set_journal_status(entry.id, "failed")?;
                report.failed += 1;
                continue;
            }
            let mut completed = true;
            if fs::symlink_metadata(&src).is_ok() {
                let src_meta = fs::symlink_metadata(&src).ok();
                let src_same = src_meta
                    .as_ref()
                    .is_some_and(|m| m.file_type().is_file() && !m.file_type().is_symlink())
                    && hash_file(&src).map(|h| h == entry.hash).unwrap_or(false);
                if src_same {
                    match fs::remove_file(&src) {
                        Ok(()) => {
                            let _ =
                                fsutil::sync_dir(src.parent().unwrap_or_else(|| Path::new(".")));
                        }
                        Err(e) => {
                            completed = false;
                            report
                                .errors
                                .push(format!("finish move remove {}: {e:#}", src.display()));
                        }
                    }
                } else {
                    completed = false;
                    report.errors.push(format!(
                        "unfinished move of {}: source still exists with different content",
                        entry.src
                    ));
                }
            }
            if completed {
                cat.rename_file_path(&entry.src, &entry.dst)?;
                let _ = fsutil::sync_dir(dst.parent().unwrap_or_else(|| Path::new(".")));
                cat.set_journal_status(entry.id, "ok")?;
                report.adopted += 1;
            } else {
                cat.set_journal_status(entry.id, "failed")?;
                report.failed += 1;
            }
            continue;
        }
        if entry.dst.is_empty() {
            cat.set_journal_status(entry.id, "failed")?;
            report.failed += 1;
            continue;
        }
        let resolved = resolve_journal_path(&entry.dst);
        let canon = fsutil::resolve_existing(&resolved);
        let mut ok = resolved.is_file() && in_outs(&canon);
        if ok && !entry.hash.is_empty() {
            ok = hash_file(&resolved)
                .map(|h| h == entry.hash)
                .unwrap_or(false);
        }
        if ok {
            cat.set_journal_status(entry.id, "ok")?;
            report.adopted += 1;
        } else {
            cat.set_journal_status(entry.id, "failed")?;
            report.failed += 1;
        }
    }
    for out in outs_canon {
        if out.is_dir() {
            for item in walkdir::WalkDir::new(&out).follow_links(false) {
                let Ok(e) = item else {
                    continue;
                };
                if !e.file_type().is_file() {
                    continue;
                }
                let name = e.file_name().to_string_lossy();
                if fsutil::is_tmp_name(&name) {
                    match fs::remove_file(e.path()) {
                        Ok(()) => report.tmp_removed += 1,
                        Err(err) => report.errors.push(format!("{}: {err}", e.path().display())),
                    }
                }
            }
        }
    }
    Ok(report)
}

pub fn apply(
    cat: &mut Catalog,
    plan: &Plan,
    out: &Path,
    state: &Path,
    progress: &Progress,
) -> Result<ApplyReport> {
    apply_inner(cat, plan, out, state, true, progress)
}

pub fn preview(
    cat: &mut Catalog,
    plan: &Plan,
    out: &Path,
    state: &Path,
    progress: &Progress,
) -> Result<ApplyReport> {
    apply_inner(cat, plan, out, state, false, progress)
}

fn apply_inner(
    cat: &mut Catalog,
    plan: &Plan,
    out: &Path,
    state: &Path,
    mutate: bool,
    progress: &Progress,
) -> Result<ApplyReport> {
    progress.check_cancel()?;
    dedup::validate_plan(plan, cat)?;
    let out = fsutil::resolve_existing(out);
    let out = out.as_path();
    let roots = cat.roots()?;
    let manifest_dir = state.join("manifests");
    fs::create_dir_all(&manifest_dir)?;
    let decisions_path = state.join("manifests").join("review.decisions.json");
    let decisions = review::load_decisions(&decisions_path, plan)?;
    let policy = review::ActionPolicy::new(plan, decisions.as_ref());

    let mut hasher = blake3::Hasher::new();
    for group in &plan.groups {
        let active: Vec<_> = group
            .copies
            .iter()
            .filter(|c| policy.should_remove(&c.path))
            .collect();
        if active.is_empty() {
            continue;
        }
        hasher.update(group.kind.as_bytes());
        hasher.update(b"\n");
        for copy in active {
            hasher.update(copy.path.as_bytes());
            hasher.update(b"\0");
        }
        hasher.update(b"\n");
    }
    let op_hash = hasher.finalize().to_hex();
    let stage_base = out.join("Duplicates").join("Staged").join(&op_hash[..12]);

    let total: u64 = plan
        .groups
        .iter()
        .map(|g| {
            g.copies
                .iter()
                .filter(|c| policy.should_remove(&c.path))
                .count() as u64
        })
        .sum();
    progress.set_phase("staging", total, "files");
    let mut report = ApplyReport {
        applied: mutate,
        ..Default::default()
    };
    let mut requests: Vec<MoveRequest> = Vec::new();
    let mut meta: std::collections::HashMap<String, (String, i64)> =
        std::collections::HashMap::new();
    for group in &plan.groups {
        progress.check_cancel()?;
        let active_copies: Vec<_> = group
            .copies
            .iter()
            .filter(|c| policy.should_remove(&c.path))
            .collect();
        if active_copies.is_empty() {
            continue;
        }
        report.groups += 1;
        report.copies += active_copies.len();
        for copy in active_copies {
            progress.inc(1);
            let src = Path::new(&copy.path);
            let Some((root_id, rel)) = locate(&roots, &copy.path) else {
                report.errors.push(ApplyError::new(
                    ErrorCode::NotFound,
                    "root",
                    copy.path.clone(),
                    "no scan root matches this path; rescan the root first",
                ));
                continue;
            };
            let dst = stage_base.join(root_id).join(&rel);
            let dst_str = dst.to_string_lossy().into_owned();
            if dst.exists() {
                if src.exists() {
                    report.conflicts += 1;
                    report.errors.push(ApplyError::new(
                        ErrorCode::Conflict,
                        "conflict",
                        copy.path.clone(),
                        format!("destination exists: {dst_str}"),
                    ));
                    report.items.push(Item {
                        kind: group.kind.clone(),
                        src: copy.path.clone(),
                        dst: dst_str,
                        action: "conflict".into(),
                        status: "error".into(),
                    });
                } else {
                    report.skipped += 1;
                    report.items.push(Item {
                        kind: group.kind.clone(),
                        src: copy.path.clone(),
                        dst: dst_str,
                        action: "skipped".into(),
                        status: "skipped_exists".into(),
                    });
                }
                continue;
            }
            if !src.exists() {
                report.errors.push(ApplyError::new(
                    ErrorCode::SourceMissing,
                    "missing",
                    copy.path.clone(),
                    "source file not found",
                ));
                continue;
            }
            let expected_hash = match cat.file_hash(&copy.path)? {
                Some(h) if !h.is_empty() => h,
                _ => {
                    report.errors.push(ApplyError::new(
                        ErrorCode::SourceChanged,
                        "hash",
                        copy.path.clone(),
                        "no catalog hash for source; rescan and replan first",
                    ));
                    continue;
                }
            };
            if !mutate {
                report.items.push(Item {
                    kind: group.kind.clone(),
                    src: copy.path.clone(),
                    dst: dst_str,
                    action: "planned".into(),
                    status: "planned".into(),
                });
                continue;
            }
            meta.insert(dst_str.clone(), (group.kind.clone(), copy.size));
            requests.push(MoveRequest {
                op: format!("move:staging:{}", group.kind),
                kind: group.kind.clone(),
                src: src.to_path_buf(),
                dst,
                expected_hash,
            });
        }
    }

    if !requests.is_empty() {
        let move_report = mover::execute_moves(cat, state, &requests, progress)?;
        for err in move_report.errors {
            if err.code == ErrorCode::Conflict {
                report.conflicts += 1;
            }
            report.errors.push(err);
        }
        for item in move_report.items {
            let (kind, size) = meta
                .get(&item.dst)
                .cloned()
                .unwrap_or_else(|| (String::new(), 0));
            if item.status == "moved" {
                report.placed += 1;
                report.bytes += size;
                if item.via == "copy" {
                    report.copied += 1;
                } else {
                    report.hardlinked += 1;
                }
                report.items.push(Item {
                    kind,
                    src: item.src,
                    dst: item.dst,
                    action: item.via,
                    status: "placed".into(),
                });
            } else {
                report.items.push(Item {
                    kind,
                    src: item.src,
                    dst: item.dst,
                    action: "failed".into(),
                    status: "error".into(),
                });
            }
        }
    }

    let manifest = manifest_dir.join("dedup.apply.json");
    fsutil::atomic_write(
        &manifest,
        format!("{}\n", serde_json::to_string_pretty(&report)?).as_bytes(),
    )?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dedup;
    use crate::scan::scan;

    fn tmpdir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sift-apply-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn apply_moves_copies_to_staging_idempotently_and_journals() {
        let dir = tmpdir("apply");
        let root = dir.join("root");
        let out = dir.join("out");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.jpg"), b"same-bytes").unwrap();
        // ensure different mtime so keeper is deterministic
        std::thread::sleep(std::time::Duration::from_millis(10));
        fs::write(root.join("b.jpg"), b"same-bytes").unwrap();
        fs::write(root.join("c.jpg"), b"unique").unwrap();

        let mut cat = Catalog::open(&out.join(".sift").join("catalog.sqlite")).unwrap();
        let pg = crate::progress::Progress::noop();
        scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
        let plan = dedup::plan(&mut cat, &["exact".to_string()], &dir.join("frames"), &pg).unwrap();
        assert_eq!(plan.groups.len(), 1);
        let copy_path = plan.groups[0].copies[0].path.clone();

        let pg2 = crate::progress::Progress::noop();
        let r1 = apply(&mut cat, &plan, &out, &out, &pg2).unwrap();
        assert_eq!(r1.placed, 1);
        assert_eq!(r1.errors.len(), 0);
        assert!(
            !Path::new(&copy_path).exists(),
            "duplicate moved out of source"
        );
        let placed = &r1.items[0];
        assert!(Path::new(&placed.dst).exists(), "staged copy exists");
        let staged = crate::fsutil::resolve_existing(&out)
            .join("Duplicates")
            .join("Staged");
        assert!(
            Path::new(&placed.dst).starts_with(&staged),
            "unexpected staging path: {} (expected under {})",
            placed.dst,
            staged.display()
        );
        let journal = out.join("manifests").join("journal.jsonl");
        let text = fs::read_to_string(&journal).unwrap();
        assert_eq!(text.lines().count(), 1);
        let journal_line: serde_json::Value =
            serde_json::from_str(text.lines().next().unwrap()).unwrap();
        assert_eq!(journal_line["src"], copy_path.as_str());
        assert!(out.join("manifests").join("dedup.apply.json").exists());

        let r2 = apply(&mut cat, &plan, &out, &out, &pg2).unwrap();
        assert_eq!(r2.placed, 0);
        assert_eq!(r2.skipped, 1);
        assert_eq!(r2.errors.len(), 0);
        assert_eq!(fs::read_to_string(&journal).unwrap().lines().count(), 1);

        // conflicting existing destination is reported, not overwritten when source exists
        fs::remove_file(&placed.dst).unwrap();
        fs::write(&placed.dst, b"different").unwrap();
        fs::write(&copy_path, b"same-bytes").unwrap();
        let r3 = apply(&mut cat, &plan, &out, &out, &pg2).unwrap();
        assert_eq!(r3.conflicts, 1);
        assert_eq!(r3.placed, 0);
        assert_eq!(fs::read(&placed.dst).unwrap(), b"different");
        assert_eq!(fs::read(&copy_path).unwrap(), b"same-bytes");

        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn journal_records_op_id_and_content_hash() {
        let dir = tmpdir("journalhash");
        let root = dir.join("root");
        let out = dir.join("out");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.jpg"), b"same-bytes").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        fs::write(root.join("b.jpg"), b"same-bytes").unwrap();
        let mut cat = Catalog::open(&out.join(".sift").join("catalog.sqlite")).unwrap();
        let pg = crate::progress::Progress::noop();
        scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
        let plan = dedup::plan(&mut cat, &["exact".to_string()], &dir.join("frames"), &pg).unwrap();
        let r = apply(&mut cat, &plan, &out, &out, &pg).unwrap();
        assert_eq!(r.placed, 1);
        let entries = cat.journal_entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0].hash,
            blake3::hash(b"same-bytes").to_hex().to_string()
        );
        assert!(!entries[0].op_id.is_empty());
        let journal = fs::read_to_string(out.join("manifests").join("journal.jsonl")).unwrap();
        assert!(journal.contains("\"op_id\""));
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reconcile_adopts_crashed_intent_and_removes_tmp() {
        let dir = tmpdir("reconcile");
        let root = dir.join("root");
        let out = dir.join("out");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.jpg"), b"same-bytes").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        fs::write(root.join("b.jpg"), b"same-bytes").unwrap();
        let mut cat = Catalog::open(&out.join(".sift").join("catalog.sqlite")).unwrap();
        let pg = crate::progress::Progress::noop();
        scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
        let plan = dedup::plan(&mut cat, &["exact".to_string()], &dir.join("frames"), &pg).unwrap();
        let r = apply(&mut cat, &plan, &out, &out, &pg).unwrap();
        let dst = r.items[0].dst.clone();
        let hash = blake3::hash(b"same-bytes").to_hex().to_string();

        // Simulate crash after place but before journal_finish: revert row to intent.
        let id = cat.journal_entries().unwrap()[0].id;
        cat.set_journal_status(id, "intent").unwrap();
        assert!(cat.journal_entries().unwrap().is_empty());

        // Orphan temp files from a killed copy.
        fs::create_dir_all(out.join("sorted")).unwrap();
        let tmp1 = out.join("sorted").join(".sift-tmp-999-0");
        let tmp2 = out.join("_quarantine").join(".x.sift-tmp-999");
        fs::create_dir_all(tmp2.parent().unwrap()).unwrap();
        fs::write(&tmp1, b"partial").unwrap();
        fs::write(&tmp2, b"partial").unwrap();
        let keep = out.join("sorted").join("keep.jpg");
        fs::write(&keep, b"keep").unwrap();

        let rep = reconcile(&mut cat, &out).unwrap();
        assert_eq!(rep.adopted, 1);
        assert_eq!(rep.tmp_removed, 2);
        assert!(!tmp1.exists() && !tmp2.exists());
        assert!(keep.exists());
        let entries = cat.journal_entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].hash, hash);
        assert_eq!(entries[0].dst, dst);
        assert!(Path::new(&dst).exists());
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reconcile_marks_intent_failed_when_file_missing_or_changed() {
        let dir = tmpdir("reconcilefail");
        let out = dir.join("out");
        fs::create_dir_all(&out).unwrap();
        let mut cat = Catalog::open(&out.join(".sift").join("catalog.sqlite")).unwrap();
        let good = out.join("sorted").join("good.jpg");
        fs::create_dir_all(good.parent().unwrap()).unwrap();
        fs::write(&good, b"new-user-data").unwrap();
        let missing = out.join("sorted").join("missing.jpg");
        let idle = out.join("sorted").join("idle.jpg");
        fs::write(&idle, b"x").unwrap();
        let h = blake3::hash(b"original").to_hex().to_string();
        cat.insert_journal(
            "op1",
            "organize:x",
            "",
            &good.to_string_lossy(),
            &h,
            "intent",
        )
        .unwrap();
        cat.insert_journal(
            "op2",
            "organize:x",
            "",
            &missing.to_string_lossy(),
            &h,
            "intent",
        )
        .unwrap();
        let rep = reconcile(&mut cat, &out).unwrap();
        assert_eq!(rep.adopted, 0);
        assert_eq!(rep.failed, 2);
        assert!(cat.journal_entries().unwrap().is_empty());
        assert!(cat.journal_intents().unwrap().is_empty());
        assert_eq!(fs::read(&good).unwrap(), b"new-user-data");
        assert!(idle.exists());
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn repair_jsonl_rebuilds_missing_and_partial_audit_log() {
        let dir = tmpdir("repairjsonl");
        let state = dir.join("state");
        let mut cat = Catalog::open(&state.join("catalog.sqlite")).unwrap();
        let id = cat
            .insert_journal(
                "op1",
                "move:dates:2024-01",
                "/src/a.jpg",
                "/out/a.jpg",
                "h1",
                "intent",
            )
            .unwrap();
        cat.finish_journal(id, "dates", "ok").unwrap();
        assert!(!state.join("manifests").join("journal.jsonl").exists());

        let rep = repair_journal_jsonl(&cat, &state).unwrap();
        assert!(rep.repaired);
        assert_eq!(rep.lines, 1);
        let path = state.join("manifests").join("journal.jsonl");
        let text = fs::read_to_string(&path).unwrap();
        let line: serde_json::Value = serde_json::from_str(text.trim()).unwrap();
        assert_eq!(line["op"], "move:dates:2024-01");
        assert_eq!(line["kind"], "dates");
        assert_eq!(line["status"], "ok");
        assert_eq!(line["hash"], "h1");

        let rep = repair_journal_jsonl(&cat, &state).unwrap();
        assert!(!rep.repaired);
        fs::write(&path, "{\"truncated\":").unwrap();
        let rep = repair_journal_jsonl(&cat, &state).unwrap();
        assert!(rep.repaired);
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    fn catalog_ref(cat: &Catalog, path: &Path) -> dedup::FileRef {
        let p = path.to_string_lossy().into_owned();
        let row = cat
            .dedup_rows()
            .unwrap()
            .into_iter()
            .find(|r| r.path == p)
            .unwrap_or_else(|| panic!("missing catalog row for {p}"));
        dedup::FileRef {
            path: row.path,
            size: row.size,
            mtime_ns: row.mtime_ns,
            hash: row.hash,
        }
    }

    fn catalog_roots(cat: &Catalog) -> Vec<String> {
        let mut roots: Vec<String> = cat.roots().unwrap().into_iter().map(|(_, p)| p).collect();
        roots.sort();
        roots
    }

    #[test]
    fn similar_groups_are_not_applied() {
        let dir = tmpdir("review");
        let root = dir.join("root");
        let out = dir.join("out");
        fs::create_dir_all(&root).unwrap();
        let root = fs::canonicalize(&root).unwrap();
        fs::write(root.join("a.jpg"), b"a").unwrap();
        fs::write(root.join("b.jpg"), b"b").unwrap();
        let mut cat = Catalog::open(&out.join(".sift").join("catalog.sqlite")).unwrap();
        let pg = crate::progress::Progress::noop();
        scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
        let mut plan = Plan {
            kinds: vec!["similar".into()],
            groups: vec![dedup::Group {
                kind: "similar".into(),
                hash: "x".into(),
                keeper: catalog_ref(&cat, &root.join("a.jpg")),
                copies: vec![catalog_ref(&cat, &root.join("b.jpg"))],
                review_only: true,
            }],
            ..Default::default()
        };
        plan.seal(catalog_roots(&cat));
        let r = apply(&mut cat, &plan, &out, &out, &pg).unwrap();
        assert_eq!(r.groups, 0);
        assert_eq!(r.placed, 0);
        assert!(!out.join("_quarantine").exists());
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn non_exact_groups_require_approval_for_apply() {
        for kind in ["creation", "resized", "similar", "video"] {
            let dir = tmpdir(&format!("approval-{kind}"));
            let root = dir.join("root");
            let out = dir.join("out");
            fs::create_dir_all(&root).unwrap();
            let root = fs::canonicalize(&root).unwrap();
            let a = root.join("a.jpg");
            let b = root.join("b.jpg");
            fs::write(&a, b"keeper").unwrap();
            fs::write(&b, b"copy").unwrap();
            let mut cat = Catalog::open(&out.join(".sift").join("catalog.sqlite")).unwrap();
            let pg = crate::progress::Progress::noop();
            scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
            let group = dedup::Group {
                kind: kind.into(),
                hash: "x".into(),
                keeper: catalog_ref(&cat, &a),
                copies: vec![catalog_ref(&cat, &b)],
                review_only: false,
            };
            let mut plan = Plan {
                kinds: vec![kind.into()],
                groups: vec![group],
                ..Default::default()
            };
            plan.seal(catalog_roots(&cat));
            let blocked = apply(&mut cat, &plan, &out, &out, &pg).unwrap();
            assert_eq!(blocked.groups, 0, "{kind} must require review");
            assert_eq!(blocked.placed, 0, "{kind} must not stage without approval");
            assert!(b.exists());

            let id = crate::review::group_id(&plan.groups[0]);
            let decisions = serde_json::json!({
                "version": 4,
                "plan_digest": plan.digest,
                "groups": [{
                    "id": id,
                    "kind": kind,
                    "keeper": plan.groups[0].keeper.path,
                    "copies": [plan.groups[0].copies[0].path],
                    "states": [{"path": plan.groups[0].copies[0].path, "state": "remove"}]
                }]
            });
            fs::create_dir_all(out.join("manifests")).unwrap();
            fs::write(
                out.join("manifests").join("review.decisions.json"),
                serde_json::to_string(&decisions).unwrap(),
            )
            .unwrap();
            let allowed = apply(&mut cat, &plan, &out, &out, &pg).unwrap();
            assert_eq!(allowed.placed, 1, "{kind} approved copy should stage");
            assert_eq!(allowed.errors.len(), 0);
            drop(cat);
            fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn edited_or_stale_plan_fails_closed_before_apply() {
        let dir = tmpdir("stale-plan");
        let root = dir.join("root");
        let out = dir.join("out");
        fs::create_dir_all(&root).unwrap();
        let root = fs::canonicalize(&root).unwrap();
        fs::write(root.join("a.jpg"), b"same-bytes").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        fs::write(root.join("b.jpg"), b"same-bytes").unwrap();
        let mut cat = Catalog::open(&out.join(".sift").join("catalog.sqlite")).unwrap();
        let pg = crate::progress::Progress::noop();
        scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
        let plan = dedup::plan(&mut cat, &["exact".to_string()], &dir.join("frames"), &pg).unwrap();

        let mut edited = plan;
        edited.bytes_reclaimable += 1;
        let err = apply(&mut cat, &edited, &out, &out, &pg).unwrap_err();
        assert!(format!("{err:#}").contains("digest mismatch"), "{err:#}");

        // Recompute the digest after forcing an invalid policy flag: still refused by policy check.
        edited.groups[0].review_only = true;
        edited.digest = edited.compute_digest();
        let err = apply(&mut cat, &edited, &out, &out, &pg).unwrap_err();
        assert!(
            format!("{err:#}").contains("review_only inconsistent"),
            "{err:#}"
        );

        // File changed and rescanned after plan generation: catalog identity mismatch.
        let plan = dedup::plan(&mut cat, &["exact".to_string()], &dir.join("frames"), &pg).unwrap();
        fs::write(root.join("b.jpg"), b"changed-bytes").unwrap();
        scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
        let err = apply(&mut cat, &plan, &out, &out, &pg).unwrap_err();
        assert!(format!("{err:#}").contains("stale"), "{err:#}");

        // Adding another scan root changes plan roots.
        let plan = dedup::plan(&mut cat, &["exact".to_string()], &dir.join("frames"), &pg).unwrap();
        let root2 = dir.join("root2");
        fs::create_dir_all(&root2).unwrap();
        fs::write(root2.join("c.jpg"), b"other").unwrap();
        scan(&mut cat, std::slice::from_ref(&root2), None, &pg).unwrap();
        let err = apply(&mut cat, &plan, &out, &out, &pg).unwrap_err();
        assert!(format!("{err:#}").contains("roots differ"), "{err:#}");

        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn plan_metadata_mismatches_fail_validation() {
        let mut plan = Plan {
            kinds: vec!["exact".into()],
            ..Default::default()
        };
        plan.seal(Vec::new());
        plan.validate_static().unwrap();

        let mut p = plan.clone();
        p.schema_version = 1;
        assert!(format!("{:#}", p.validate_static().unwrap_err()).contains("schema version"));

        let mut p = plan.clone();
        p.policy_version += 1;
        p.digest = p.compute_digest();
        assert!(format!("{:#}", p.validate_static().unwrap_err()).contains("policy version"));

        let mut p = plan.clone();
        p.algorithm_version += 1;
        p.digest = p.compute_digest();
        assert!(format!("{:#}", p.validate_static().unwrap_err()).contains("algorithm version"));

        let mut p = plan.clone();
        p.thresholds.similar_max_bits += 1;
        p.digest = p.compute_digest();
        assert!(format!("{:#}", p.validate_static().unwrap_err()).contains("thresholds"));
    }
}
