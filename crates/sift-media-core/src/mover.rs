use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::apply::{append_journal_line, new_op_id};
use crate::catalog::Catalog;
use crate::error::{ErrorCode, ErrorRecord, coded, error_code};
use crate::fsutil;
use crate::progress::Progress;
use crate::scan::hash_file;

const MOVE_BATCH: usize = 256;

#[derive(Debug, Clone)]
pub struct MoveRequest {
    pub op: String,
    pub kind: String,
    pub src: PathBuf,
    pub dst: PathBuf,
    pub expected_hash: String,
}

pub type MoveError = ErrorRecord;

#[derive(Debug, Serialize)]
pub struct MoveItem {
    pub src: String,
    pub dst: String,
    pub status: String,
    pub via: String,
}

#[derive(Debug, Default, Serialize)]
pub struct MoveReport {
    pub moved: usize,
    pub failed: usize,
    pub items: Vec<MoveItem>,
    pub errors: Vec<MoveError>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MoveVia {
    Rename,
    Link,
    Copy,
}

impl MoveVia {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            MoveVia::Rename | MoveVia::Link => "move",
            MoveVia::Copy => "copy",
        }
    }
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

pub(crate) fn move_path(
    src: &Path,
    dst: &Path,
    expected_hash: &str,
    force_copy: bool,
    failpoint: Option<&str>,
) -> Result<MoveVia> {
    move_path_inner(src, dst, expected_hash, true, force_copy, failpoint)
}

/// Move a file whose source content was already verified against expected_hash
/// immediately before this call. Copy fallback still verifies the copied temp.
pub(crate) fn move_path_preverified(
    src: &Path,
    dst: &Path,
    expected_hash: &str,
    force_copy: bool,
    failpoint: Option<&str>,
) -> Result<MoveVia> {
    move_path_inner(src, dst, expected_hash, false, force_copy, failpoint)
}

fn move_path_inner(
    src: &Path,
    dst: &Path,
    expected_hash: &str,
    verify_source: bool,
    force_copy: bool,
    failpoint: Option<&str>,
) -> Result<MoveVia> {
    if src == dst {
        return Err(coded(
            ErrorCode::InvalidInput,
            "source and destination are the same path",
        ));
    }
    let meta = fs::symlink_metadata(src).with_context(|| format!("stat {}", src.display()))?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err(coded(
            ErrorCode::InvalidInput,
            format!("source is not a regular file: {}", src.display()),
        ));
    }
    if expected_hash.is_empty() {
        return Err(coded(
            ErrorCode::InvalidInput,
            format!("missing expected content hash for {}", src.display()),
        ));
    }
    if verify_source {
        let actual = hash_file(src).with_context(|| format!("hash {}", src.display()))?;
        if actual != expected_hash {
            return Err(coded(
                ErrorCode::SourceChanged,
                format!(
                    "source content changed since scan: {} (expected {}, got {})",
                    src.display(),
                    expected_hash,
                    actual
                ),
            ));
        }
    }
    if fs::symlink_metadata(dst).is_ok() {
        return Err(coded(
            ErrorCode::Conflict,
            format!("destination exists: {}", dst.display()),
        ));
    }
    fsutil::create_parent(dst)?;

    if !force_copy {
        // On Windows, concurrent MoveFileExW calls without REPLACE_EXISTING can
        // both report success in a tight race. CreateHardLinkW is an atomic
        // no-replace create on NTFS, so use link+unlink first there.
        #[cfg(target_os = "windows")]
        {
            match fs::hard_link(src, dst) {
                Ok(()) => {
                    if let Err(e) = fs::remove_file(src) {
                        let _ = fs::remove_file(dst);
                        return Err(e).with_context(|| format!("remove {}", src.display()));
                    }
                    return Ok(MoveVia::Link);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    return Err(coded(
                        ErrorCode::Conflict,
                        format!("destination exists: {}", dst.display()),
                    ));
                }
                Err(_) => {}
            }
        }
        match fsutil::rename_no_replace(src, dst) {
            Ok(()) => return Ok(MoveVia::Rename),
            Err(e) if fsutil::is_exists_error(&e) => {
                return Err(coded(
                    ErrorCode::Conflict,
                    format!("destination exists: {}", dst.display()),
                ));
            }
            Err(_) => {}
        }
        match fs::hard_link(src, dst) {
            Ok(()) => {
                if let Err(e) = fs::remove_file(src) {
                    let _ = fs::remove_file(dst);
                    return Err(e).with_context(|| format!("remove {}", src.display()));
                }
                return Ok(MoveVia::Link);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err(coded(
                    ErrorCode::Conflict,
                    format!("destination exists: {}", dst.display()),
                ));
            }
            Err(_) => {}
        }
    }

    let tmp = fsutil::tmp_path(dst);
    let copy_res = (|| -> Result<()> {
        if failpoint == Some("copy_write_enospc") {
            let mut input = File::open(src)?;
            let mut out = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
            let mut buf = [0u8; 4096];
            let n = input.read(&mut buf)?;
            if n > 0 {
                out.write_all(&buf[..n])?;
            }
            out.sync_all()?;
            return Err(coded(ErrorCode::DiskFull, "simulated disk full"));
        }
        fsutil::copy_to_new_tmp(src, &tmp)?;
        if failpoint == Some("copy_corrupt_tmp") {
            fs::write(&tmp, b"corrupted-copy")?;
        }
        let copied_hash = hash_file(&tmp).with_context(|| format!("hash {}", tmp.display()))?;
        if copied_hash != expected_hash {
            return Err(coded(
                ErrorCode::SourceChanged,
                "copied content hash mismatch",
            ));
        }
        if let Ok(modified) = meta.modified()
            && let Ok(f) = OpenOptions::new().write(true).open(&tmp)
        {
            let _ = f.set_times(fs::FileTimes::new().set_modified(modified));
        }
        match fs::hard_link(&tmp, dst) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err(coded(
                    ErrorCode::Conflict,
                    format!("destination exists: {}", dst.display()),
                ));
            }
            Err(_) => fsutil::copy_create_new(&tmp, dst)?,
        }
        fsutil::sync_file(dst)?;
        Ok(())
    })();
    let _ = fs::remove_file(&tmp);
    copy_res?;
    if let Err(e) = fs::remove_file(src) {
        let _ = fs::remove_file(dst);
        return Err(e).with_context(|| format!("remove {}", src.display()));
    }
    Ok(MoveVia::Copy)
}

pub fn execute_moves(
    cat: &mut Catalog,
    state: &Path,
    requests: &[MoveRequest],
    progress: &Progress,
) -> Result<MoveReport> {
    let failpoint = debug_failpoint();
    execute_moves_inner(cat, state, requests, progress, failpoint.as_deref())
}

fn execute_moves_inner(
    cat: &mut Catalog,
    state: &Path,
    requests: &[MoveRequest],
    progress: &Progress,
    failpoint: Option<&str>,
) -> Result<MoveReport> {
    progress.check_cancel()?;
    progress.set_phase("move", requests.len() as u64, "files");
    let mut report = MoveReport::default();
    let run_op_id = new_op_id();
    for chunk in requests.chunks(MOVE_BATCH) {
        progress.check_cancel()?;
        let mut pending: Vec<&MoveRequest> = Vec::new();
        for req in chunk {
            match fs::symlink_metadata(&req.src) {
                Ok(m) if !m.file_type().is_symlink() && m.file_type().is_file() => {}
                Ok(_) => {
                    report.failed += 1;
                    report.errors.push(MoveError::new(
                        ErrorCode::InvalidInput,
                        "source",
                        req.src.to_string_lossy().into_owned(),
                        "source is not a regular file",
                    ));
                    continue;
                }
                Err(e) => {
                    report.failed += 1;
                    let code = ErrorCode::from_io(&e);
                    let error = format!("{e:#}");
                    report.errors.push(MoveError::new(
                        code,
                        "source",
                        req.src.to_string_lossy().into_owned(),
                        error,
                    ));
                    continue;
                }
            }
            if fs::symlink_metadata(&req.dst).is_ok() {
                report.failed += 1;
                report.errors.push(MoveError::new(
                    ErrorCode::Conflict,
                    "conflict",
                    req.dst.to_string_lossy().into_owned(),
                    "destination exists",
                ));
                continue;
            }
            pending.push(req);
        }
        if pending.is_empty() {
            continue;
        }
        let op_ids: Vec<String> = pending.iter().map(|_| run_op_id.clone()).collect();
        let srcs: Vec<String> = pending
            .iter()
            .map(|r| r.src.to_string_lossy().into_owned())
            .collect();
        let dsts: Vec<String> = pending
            .iter()
            .map(|r| r.dst.to_string_lossy().into_owned())
            .collect();
        let rows: Vec<(&str, &str, &str, &str, &str, &str)> = pending
            .iter()
            .enumerate()
            .map(|(i, r)| {
                (
                    op_ids[i].as_str(),
                    r.op.as_str(),
                    r.kind.as_str(),
                    srcs[i].as_str(),
                    dsts[i].as_str(),
                    r.expected_hash.as_str(),
                )
            })
            .collect();
        let ids = cat.insert_journal_intents(&rows)?;
        if failpoint == Some("intent_before_move") {
            bail!("simulated crash at intent_before_move");
        }

        let force_copy = failpoint.is_some_and(|f| f.starts_with("copy_"));
        let mut statuses: Vec<(i64, &'static str)> = Vec::with_capacity(pending.len());
        let mut path_updates: Vec<(String, String)> = Vec::new();
        let mut synced_dirs: HashSet<PathBuf> = HashSet::new();
        for (i, req) in pending.iter().enumerate() {
            progress.inc(1);
            match move_path(
                &req.src,
                &req.dst,
                &req.expected_hash,
                force_copy,
                failpoint,
            ) {
                Ok(via) => {
                    if let Some(parent) = req.dst.parent() {
                        synced_dirs.insert(parent.to_path_buf());
                    }
                    if let Some(parent) = req.src.parent() {
                        synced_dirs.insert(parent.to_path_buf());
                    }
                    report.moved += 1;
                    statuses.push((ids[i], "ok"));
                    path_updates.push((srcs[i].clone(), dsts[i].clone()));
                    report.items.push(MoveItem {
                        src: srcs[i].clone(),
                        dst: dsts[i].clone(),
                        status: "moved".into(),
                        via: via.as_str().into(),
                    });
                    if failpoint == Some("move_before_commit") {
                        bail!("simulated crash at move_before_commit");
                    }
                }
                Err(e) => {
                    report.failed += 1;
                    statuses.push((ids[i], "failed"));
                    report.items.push(MoveItem {
                        src: srcs[i].clone(),
                        dst: dsts[i].clone(),
                        status: "failed".into(),
                        via: String::new(),
                    });
                    let code = error_code(&e);
                    let error = format!("{e:#}");
                    report
                        .errors
                        .push(MoveError::new(code, "move", srcs[i].clone(), error));
                    if failpoint == Some("copy_write_enospc") {
                        bail!("simulated disk full");
                    }
                }
            }
        }
        fsutil::sync_dirs(&synced_dirs)?;
        cat.commit_moves(&statuses, &path_updates)?;
        for (i, req) in pending.iter().enumerate() {
            let status = if statuses[i].1 == "ok" {
                "ok"
            } else {
                "failed"
            };
            append_journal_line(
                state,
                &op_ids[i],
                &req.op,
                &req.kind,
                &srcs[i],
                &dsts[i],
                &req.expected_hash,
                "",
                status,
            )?;
        }
        progress.check_cancel()?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress::Progress;
    use crate::scan::scan;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmpdir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sift-mover-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    fn hash_bytes(bytes: &[u8]) -> String {
        blake3::hash(bytes).to_hex().to_string()
    }

    #[test]
    fn move_revalidates_changed_source_and_keeps_it() {
        let dir = tmpdir("changed");
        let src = dir.join("a.jpg");
        let dst = dir.join("out").join("a.jpg");
        fs::write(&src, b"planned").unwrap();
        let expected = hash_bytes(b"planned");
        fs::write(&src, b"changed").unwrap();
        let err = move_path(&src, &dst, &expected, false, None)
            .unwrap_err()
            .to_string();
        assert!(err.contains("changed since scan"), "{err}");
        assert_eq!(fs::read(&src).unwrap(), b"changed");
        assert!(!dst.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn move_never_overwrites_existing_destination() {
        let dir = tmpdir("conflict");
        let src = dir.join("a.jpg");
        let dst = dir.join("out").join("a.jpg");
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        fs::write(&src, b"source").unwrap();
        fs::write(&dst, b"existing").unwrap();
        let expected = hash_bytes(b"source");
        let err = move_path(&src, &dst, &expected, false, None)
            .unwrap_err()
            .to_string();
        assert!(err.contains("destination exists"), "{err}");
        assert_eq!(fs::read(&src).unwrap(), b"source");
        assert_eq!(fs::read(&dst).unwrap(), b"existing");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "windows",
        target_os = "android"
    ))]
    #[test]
    fn same_filesystem_move_uses_no_replace_rename() {
        let dir = tmpdir("rename");
        let src = dir.join("a.jpg");
        let dst = dir.join("out").join("a.jpg");
        fs::write(&src, b"rename-data").unwrap();
        let expected = hash_bytes(b"rename-data");
        let via = move_path(&src, &dst, &expected, false, None).unwrap();
        #[cfg(target_os = "windows")]
        assert_eq!(via, MoveVia::Link);
        #[cfg(not(target_os = "windows"))]
        assert_eq!(via, MoveVia::Rename);
        assert!(!src.exists());
        assert_eq!(fs::read(&dst).unwrap(), b"rename-data");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn copy_path_verifies_hash_then_unlinks_source() {
        let dir = tmpdir("copy");
        let src = dir.join("a.jpg");
        let dst = dir.join("out").join("a.jpg");
        fs::write(&src, b"copy-data").unwrap();
        let expected = hash_bytes(b"copy-data");
        let via = move_path(&src, &dst, &expected, true, None).unwrap();
        assert_eq!(via, MoveVia::Copy);
        assert!(!src.exists());
        assert_eq!(fs::read(&dst).unwrap(), b"copy-data");
        let leftovers = fs::read_dir(dst.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| fsutil::is_tmp_name(&e.file_name().to_string_lossy()))
            .count();
        assert_eq!(leftovers, 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn copy_path_disk_full_keeps_source_and_removes_partial() {
        let dir = tmpdir("enospc");
        let src = dir.join("a.jpg");
        let dst = dir.join("out").join("a.jpg");
        fs::write(&src, b"disk-full-data").unwrap();
        let expected = hash_bytes(b"disk-full-data");
        let err = move_path(&src, &dst, &expected, true, Some("copy_write_enospc"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("simulated disk full"), "{err}");
        assert_eq!(fs::read(&src).unwrap(), b"disk-full-data");
        assert!(!dst.exists());
        if dst.parent().unwrap().exists() {
            let leftovers = fs::read_dir(dst.parent().unwrap())
                .unwrap()
                .filter_map(Result::ok)
                .filter(|e| fsutil::is_tmp_name(&e.file_name().to_string_lossy()))
                .count();
            assert_eq!(leftovers, 0);
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn execute_moves_updates_catalog_paths_and_journal() {
        let dir = tmpdir("batch");
        let root = dir.join("root");
        let out = dir.join("out");
        let state = dir.join("state");
        fs::create_dir_all(&root).unwrap();
        let a = root.join("a.jpg");
        let b = root.join("b.jpg");
        fs::write(&a, b"one").unwrap();
        fs::write(&b, b"two").unwrap();
        let mut cat = Catalog::open(&state.join("catalog.sqlite")).unwrap();
        let pg = Progress::noop();
        scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
        let ha = cat.file_hash(&a.to_string_lossy()).unwrap().unwrap();
        let hb = cat.file_hash(&b.to_string_lossy()).unwrap().unwrap();
        let da = out.join("2024-01").join("a.jpg");
        let db = out.join("2024-01").join("b.jpg");
        let requests = vec![
            MoveRequest {
                op: "move:test:2024-01".into(),
                kind: "dates".into(),
                src: a.clone(),
                dst: da.clone(),
                expected_hash: ha.clone(),
            },
            MoveRequest {
                op: "move:test:2024-01".into(),
                kind: "dates".into(),
                src: b.clone(),
                dst: db.clone(),
                expected_hash: hb.clone(),
            },
        ];
        let report = execute_moves(&mut cat, &state, &requests, &pg).unwrap();
        assert_eq!(report.moved, 2);
        assert_eq!(report.failed, 0);
        assert!(!a.exists() && !b.exists());
        assert_eq!(fs::read(&da).unwrap(), b"one");
        assert_eq!(cat.file_hash(&da.to_string_lossy()).unwrap(), Some(ha));
        assert_eq!(cat.file_hash(&db.to_string_lossy()).unwrap(), Some(hb));
        assert_eq!(cat.file_hash(&a.to_string_lossy()).unwrap(), None);
        let entries = cat.journal_entries().unwrap();
        assert_eq!(
            entries
                .iter()
                .filter(|e| e.op == "move:test:2024-01")
                .count(),
            2
        );
        assert!(entries.iter().all(|e| e.status == "ok"));
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    fn setup_move(tag: &str) -> (PathBuf, PathBuf, PathBuf, Catalog, MoveRequest) {
        let dir = tmpdir(tag);
        let root = dir.join("root");
        let out = dir.join("out");
        let state = dir.join("state");
        fs::create_dir_all(&root).unwrap();
        let src = root.join("a.jpg");
        fs::write(&src, b"move-data").unwrap();
        let mut cat = Catalog::open(&state.join("catalog.sqlite")).unwrap();
        let pg = Progress::noop();
        scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
        let hash = cat.file_hash(&src.to_string_lossy()).unwrap().unwrap();
        let req = MoveRequest {
            op: "move:test:2024-01".into(),
            kind: "dates".into(),
            src,
            dst: out.join("2024-01").join("a.jpg"),
            expected_hash: hash,
        };
        (dir, out, state, cat, req)
    }

    #[test]
    fn failpoint_intent_aborts_before_move_and_reconcile_marks_failed() {
        let (dir, out, state, mut cat, req) = setup_move("crashintent");
        let pg = Progress::noop();
        let err = execute_moves_inner(
            &mut cat,
            &state,
            std::slice::from_ref(&req),
            &pg,
            Some("intent_before_move"),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("intent_before_move"), "{err}");
        assert!(req.src.exists());
        assert!(!req.dst.exists());
        let intents = cat.journal_intents().unwrap();
        assert_eq!(intents.len(), 1);
        let rep = crate::apply::reconcile(&mut cat, &out).unwrap();
        assert_eq!(rep.failed, 1);
        assert_eq!(rep.adopted, 0);
        assert!(req.src.exists());
        assert!(cat.journal_intents().unwrap().is_empty());
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn failpoint_after_move_reconcile_adopts_and_updates_catalog() {
        let (dir, out, state, mut cat, req) = setup_move("crashmove");
        let pg = Progress::noop();
        let hash = req.expected_hash.clone();
        let err = execute_moves_inner(
            &mut cat,
            &state,
            std::slice::from_ref(&req),
            &pg,
            Some("move_before_commit"),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("move_before_commit"), "{err}");
        assert!(!req.src.exists());
        assert!(req.dst.exists());
        let rep = crate::apply::reconcile(&mut cat, &out).unwrap();
        assert_eq!(rep.adopted, 1);
        assert_eq!(rep.failed, 0);
        assert_eq!(
            cat.file_hash(&req.dst.to_string_lossy()).unwrap(),
            Some(hash)
        );
        assert_eq!(cat.file_hash(&req.src.to_string_lossy()).unwrap(), None);
        let entries = cat.journal_entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].status, "ok");
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn undo_move_restores_source_unless_user_edited_destination() {
        let (dir, out, state, mut cat, req) = setup_move("undomove");
        let pg = Progress::noop();
        execute_moves_inner(&mut cat, &state, std::slice::from_ref(&req), &pg, None).unwrap();
        assert!(!req.src.exists());
        assert!(req.dst.exists());
        fs::write(&req.dst, b"user-edit").unwrap();
        let rep = crate::undo::undo(&mut cat, &out, &state, &pg).unwrap();
        assert_eq!(rep.restored, 0);
        assert_eq!(rep.errors.len(), 1);
        assert_eq!(rep.errors[0].stage, "modified");
        assert_eq!(fs::read(&req.dst).unwrap(), b"user-edit");
        assert!(!req.src.exists());
        fs::write(&req.dst, b"move-data").unwrap();
        let rep = crate::undo::undo(&mut cat, &out, &state, &pg).unwrap();
        assert_eq!(rep.restored, 1);
        assert_eq!(fs::read(&req.src).unwrap(), b"move-data");
        assert!(!req.dst.exists());
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn undo_batches_moves_across_chunks_and_restores_catalog() {
        let dir = tmpdir("undobatch");
        let root = dir.join("root");
        let out = dir.join("out");
        let state = dir.join("state");
        fs::create_dir_all(&root).unwrap();
        let count = 260usize;
        for i in 0..count {
            fs::write(root.join(format!("f{i:03}.jpg")), format!("data-{i}")).unwrap();
        }
        let mut cat = Catalog::open(&state.join("catalog.sqlite")).unwrap();
        let pg = Progress::noop();
        scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
        let mut requests = Vec::new();
        for i in 0..count {
            let src = root.join(format!("f{i:03}.jpg"));
            let hash = cat.file_hash(&src.to_string_lossy()).unwrap().unwrap();
            requests.push(MoveRequest {
                op: "move:test:batch".into(),
                kind: "test".into(),
                src,
                dst: out.join(format!("f{i:03}.jpg")),
                expected_hash: hash,
            });
        }
        let report = execute_moves(&mut cat, &state, &requests, &pg).unwrap();
        assert_eq!(report.moved, count);
        let report = crate::undo::undo(&mut cat, &out, &state, &pg).unwrap();
        assert_eq!(report.restored, count);
        assert_eq!(report.errors.len(), 0);
        for i in 0..count {
            let src = root.join(format!("f{i:03}.jpg"));
            assert_eq!(fs::read(&src).unwrap(), format!("data-{i}").as_bytes());
            assert!(cat.file_hash(&src.to_string_lossy()).unwrap().is_some());
        }
        let entries = cat.journal_entries().unwrap();
        assert!(entries.iter().all(|e| e.op != "move:test:batch"));
        assert_eq!(
            entries.iter().filter(|e| e.op == "undo:move").count(),
            count
        );
        assert!(files_or_empty(&out).is_empty());
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    fn files_or_empty(dir: &Path) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = walkdir::WalkDir::new(dir)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_file())
            .map(|e| e.path().to_path_buf())
            .collect();
        out.sort();
        out
    }

    #[test]
    fn reconcile_adopts_crashed_undo_move_and_rolls_back_unstarted() {
        let (dir, out, state, mut cat, req) = setup_move("undoreconcile");
        let pg = Progress::noop();
        execute_moves_inner(&mut cat, &state, std::slice::from_ref(&req), &pg, None).unwrap();
        let move_entry = cat.journal_entries().unwrap()[0].clone();

        // crash before undo moved the file back
        cat.insert_journal_intents(&[(
            "u1",
            "undo:move",
            "undo",
            &move_entry.dst,
            &move_entry.src,
            &move_entry.hash,
        )])
        .unwrap();
        let rep = crate::apply::reconcile(&mut cat, &out).unwrap();
        assert_eq!(rep.failed, 1);
        assert_eq!(rep.adopted, 0);
        assert!(req.dst.exists());
        assert!(!req.src.exists());
        assert_eq!(cat.journal_entries().unwrap().len(), 1);

        // crash after move back but before status commit
        fs::rename(&req.dst, &req.src).unwrap();
        cat.insert_journal_intents(&[(
            "u2",
            "undo:move",
            "undo",
            &move_entry.dst,
            &move_entry.src,
            &move_entry.hash,
        )])
        .unwrap();
        let rep = crate::apply::reconcile(&mut cat, &out).unwrap();
        assert_eq!(rep.adopted, 1);
        assert_eq!(
            cat.file_hash(&req.src.to_string_lossy()).unwrap(),
            Some(req.expected_hash.clone())
        );
        assert_eq!(cat.file_hash(&req.dst.to_string_lossy()).unwrap(), None);
        let entries = cat.journal_entries().unwrap();
        assert!(entries.iter().all(|e| e.op != "move:test:2024-01"));
        assert_eq!(entries.iter().filter(|e| e.op == "undo:move").count(), 1);
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }
}
