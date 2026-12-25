use anyhow::Result;
use serde::Serialize;
use std::fs;
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;
use std::time::Instant;

use crate::apply::{journal_finish, journal_start, resolve_journal_path};
use crate::catalog::Catalog;
use crate::fsutil;
use crate::progress::Progress;
use crate::scan::hash_file;
use crate::trash::{self, TrashCheck};

#[derive(Debug, Serialize)]
pub struct UndoError {
    pub path: String,
    pub stage: String,
    pub error: String,
}

#[derive(Debug, Serialize)]
pub struct UndoReport {
    pub removed: usize,
    pub restored: usize,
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

pub fn undo(
    cat: &mut Catalog,
    out: &Path,
    state: &Path,
    progress: &Progress,
) -> Result<UndoReport> {
    let start = Instant::now();
    let out_canon = fsutil::resolve_existing(out);
    let entries = cat.journal_entries()?;
    let total: u64 = entries
        .iter()
        .filter(|e| is_sift_created(&e.op) || is_clean(&e.op))
        .count() as u64;
    progress.set_phase("undo", total, "entries");
    let mut report = UndoReport {
        removed: 0,
        restored: 0,
        skipped: 0,
        errors: Vec::new(),
        elapsed_ms: 0,
    };
    for entry in entries {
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
                        cat.set_journal_status(entry.id, "restored")?;
                    }
                    _ => report.errors.push(UndoError {
                        path: entry.src.clone(),
                        stage: "restore_conflict".into(),
                        error:
                            "original path is occupied by a different file; refusing to overwrite"
                                .into(),
                    }),
                }
                continue;
            }
            match trash::check_trashed(&entry.dst, &entry.meta) {
                Ok(TrashCheck::Missing) => {
                    report.skipped += 1;
                    continue;
                }
                Ok(TrashCheck::PresentHash(h)) if h != entry.hash => {
                    report.errors.push(UndoError {
                        path: entry.dst.clone(),
                        stage: "modified".into(),
                        error: "trashed file content differs from journaled hash".into(),
                    });
                    continue;
                }
                Ok(_) => {}
                Err(e) => {
                    report.errors.push(UndoError {
                        path: entry.dst.clone(),
                        stage: "trash_check".into(),
                        error: format!("{e:#}"),
                    });
                    continue;
                }
            }
            let (jid, op_id) = match journal_start(cat, "undo", &entry.dst, &entry.src, &entry.hash)
            {
                Ok(v) => v,
                Err(e) => {
                    report.errors.push(UndoError {
                        path: entry.dst.clone(),
                        stage: "journal_intent".into(),
                        error: format!("{e:#}"),
                    });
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
                            report.errors.push(UndoError {
                                path: entry.src.clone(),
                                stage: "journal_finish".into(),
                                error: format!("{e:#}"),
                            });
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
                        report.errors.push(UndoError {
                            path: entry.src.clone(),
                            stage: "hash_after_restore".into(),
                            error: "restored file content differs from journaled hash".into(),
                        });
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
                        report.errors.push(UndoError {
                            path: entry.src.clone(),
                            stage: "hash_after_restore".into(),
                            error: format!("{e:#}"),
                        });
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
                    report.errors.push(UndoError {
                        path: entry.src.clone(),
                        stage: "restore".into(),
                        error: format!("{e:#}"),
                    });
                }
            }
            continue;
        }
        if entry.op.starts_with("move:") {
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
            if !dst_canon.starts_with(&out_canon) {
                report.errors.push(UndoError {
                    path: entry.dst.clone(),
                    stage: "outside_out".into(),
                    error: "refusing to move path outside output root".into(),
                });
                continue;
            }
            if !dst.exists() {
                report.skipped += 1;
                continue;
            }
            if !dst.is_file() {
                report.errors.push(UndoError {
                    path: entry.dst.clone(),
                    stage: "not_file".into(),
                    error: "refusing to undo move of non-file".into(),
                });
                continue;
            }
            match hash_file(&dst) {
                Ok(h) if h == entry.hash => {}
                Ok(_) => {
                    report.errors.push(UndoError {
                        path: entry.dst.clone(),
                        stage: "modified".into(),
                        error: "file content differs from journaled hash; refusing to move back"
                            .into(),
                    });
                    continue;
                }
                Err(e) => {
                    report.errors.push(UndoError {
                        path: entry.dst.clone(),
                        stage: "hash".into(),
                        error: format!("{e:#}"),
                    });
                    continue;
                }
            }
            if fs::symlink_metadata(&src).is_ok() {
                report.errors.push(UndoError {
                    path: entry.src.clone(),
                    stage: "restore_conflict".into(),
                    error: "original path is occupied; refusing to overwrite".into(),
                });
                continue;
            }
            let (jid, op_id) = match journal_start(cat, "undo", &entry.dst, &entry.src, &entry.hash)
            {
                Ok(v) => v,
                Err(e) => {
                    report.errors.push(UndoError {
                        path: entry.dst.clone(),
                        stage: "journal_intent".into(),
                        error: format!("{e:#}"),
                    });
                    continue;
                }
            };
            match crate::mover::move_path(&dst, &src, &entry.hash, false, None) {
                Ok(_) => {
                    let verified = hash_file(&src).map(|h| h == entry.hash).unwrap_or(false);
                    if verified {
                        report.restored += 1;
                        cat.set_journal_status(entry.id, "restored")?;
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
                            "ok",
                        );
                        let mut parent = dst.parent();
                        while let Some(p) = parent {
                            if p == out_canon || !p.starts_with(&out_canon) {
                                break;
                            }
                            if fs::remove_dir(p).is_err() {
                                break;
                            }
                            parent = p.parent();
                        }
                    } else {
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
                        report.errors.push(UndoError {
                            path: entry.src.clone(),
                            stage: "hash_after_restore".into(),
                            error: "restored file hash mismatch".into(),
                        });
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
                        &entry.dst,
                        &entry.src,
                        &entry.hash,
                        "failed",
                    );
                    report.errors.push(UndoError {
                        path: entry.dst.clone(),
                        stage: "restore".into(),
                        error: format!("{e:#}"),
                    });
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
            report.errors.push(UndoError {
                path: entry.dst.clone(),
                stage: "outside_out".into(),
                error: "refusing to remove path outside output root".into(),
            });
            continue;
        }
        if !resolved.exists() {
            report.skipped += 1;
            continue;
        }
        if !resolved.is_file() {
            report.errors.push(UndoError {
                path: entry.dst.clone(),
                stage: "not_file".into(),
                error: "refusing to remove non-file".into(),
            });
            continue;
        }
        if !entry.src.is_empty() {
            let src_canon = Path::new(&entry.src)
                .canonicalize()
                .unwrap_or_else(|_| fsutil::resolve_existing(Path::new(&entry.src)));
            if src_canon == resolved_canon {
                report.errors.push(UndoError {
                    path: entry.dst.clone(),
                    stage: "same_as_source".into(),
                    error: "refusing to remove original source".into(),
                });
                continue;
            }
        }
        // Content check: a file changed or recreated by the user since sift
        // placed it must never be removed.
        if !entry.hash.is_empty() {
            match hash_file(&resolved) {
                Ok(h) if h == entry.hash => {}
                Ok(_) => {
                    report.errors.push(UndoError {
                        path: entry.dst.clone(),
                        stage: "modified".into(),
                        error: "file content differs from journaled hash; refusing to remove"
                            .into(),
                    });
                    continue;
                }
                Err(e) => {
                    report.errors.push(UndoError {
                        path: entry.dst.clone(),
                        stage: "hash".into(),
                        error: format!("{e:#}"),
                    });
                    continue;
                }
            }
        }
        let (jid, op_id) = match journal_start(cat, "undo", "", &entry.dst, &entry.hash) {
            Ok(v) => v,
            Err(e) => {
                report.errors.push(UndoError {
                    path: entry.dst.clone(),
                    stage: "journal_intent".into(),
                    error: format!("{e:#}"),
                });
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
                    report.errors.push(UndoError {
                        path: entry.dst.clone(),
                        stage: "journal_finish".into(),
                        error: format!("{e:#}"),
                    });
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
                report.errors.push(UndoError {
                    path: entry.dst.clone(),
                    stage: "remove".into(),
                    error: format!("{e:#}"),
                });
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
    fn undo_removes_only_sift_created_copies() {
        let dir = tmpdir("undo");
        let (root, out, mut cat, r) = setup(&dir);
        let dst = r.items[0].dst.clone();
        assert!(Path::new(&dst).exists());
        let pg = crate::progress::Progress::noop();
        let u = undo(&mut cat, &out, &out, &pg).unwrap();
        assert_eq!(u.removed, 1);
        assert_eq!(u.errors.len(), 0);
        assert!(!Path::new(&dst).exists());
        assert!(root.join("a.jpg").exists());
        assert!(root.join("b.jpg").exists());
        let u2 = undo(&mut cat, &out, &out, &pg).unwrap();
        assert_eq!(u2.removed, 0);
        assert_eq!(u2.skipped, 1);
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
    fn undo_refuses_recreated_file_at_old_journal_path() {
        let dir = tmpdir("recreated");
        let (_root, out, mut cat, r) = setup(&dir);
        let dst = r.items[0].dst.clone();
        let pg = crate::progress::Progress::noop();
        assert_eq!(undo(&mut cat, &out, &out, &pg).unwrap().removed, 1);
        assert!(!Path::new(&dst).exists());
        // User later creates a new file at the old journaled path.
        fs::create_dir_all(Path::new(&dst).parent().unwrap()).unwrap();
        fs::write(&dst, b"new-user-file").unwrap();
        let u2 = undo(&mut cat, &out, &out, &pg).unwrap();
        assert_eq!(u2.removed, 0);
        assert_eq!(u2.errors.len(), 1);
        assert_eq!(u2.errors[0].stage, "modified");
        assert_eq!(fs::read(&dst).unwrap(), b"new-user-file");
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }
}
