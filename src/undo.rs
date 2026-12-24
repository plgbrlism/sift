use anyhow::Result;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::apply::record_journal;
use crate::catalog::Catalog;
use crate::progress::Progress;

#[derive(Debug, Serialize)]
pub struct UndoError {
    pub path: String,
    pub stage: String,
    pub error: String,
}

#[derive(Debug, Serialize)]
pub struct UndoReport {
    pub removed: usize,
    pub skipped: usize,
    pub errors: Vec<UndoError>,
    pub elapsed_ms: u128,
}

fn is_sift_created(op: &str) -> bool {
    op.starts_with("quarantine:") || op.starts_with("organize:") || op.starts_with("cluster:")
}

pub fn undo(cat: &mut Catalog, out: &Path, progress: &Progress) -> Result<UndoReport> {
    let start = Instant::now();
    let out_canon = out.canonicalize().unwrap_or_else(|_| out.to_path_buf());
    let cwd = std::env::current_dir()?;
    let entries = cat.journal_entries()?;
    let total: u64 = entries.iter().filter(|e| is_sift_created(&e.op)).count() as u64;
    progress.set_phase("undo", total, "entries");
    let mut report = UndoReport {
        removed: 0,
        skipped: 0,
        errors: Vec::new(),
        elapsed_ms: 0,
    };
    for entry in entries {
        if !is_sift_created(&entry.op) {
            continue;
        }
        progress.inc(1);
        if entry.dst.is_empty() {
            continue;
        }
        let raw = PathBuf::from(&entry.dst);
        let resolved = if raw.is_absolute() {
            raw.clone()
        } else {
            cwd.join(&raw)
        };
        let resolved_canon = resolved.canonicalize().unwrap_or_else(|_| resolved.clone());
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
                .unwrap_or_else(|_| PathBuf::from(&entry.src));
            if src_canon == resolved_canon {
                report.errors.push(UndoError {
                    path: entry.dst.clone(),
                    stage: "same_as_source".into(),
                    error: "refusing to remove original source".into(),
                });
                continue;
            }
        }
        match fs::remove_file(&resolved) {
            Ok(()) => {
                report.removed += 1;
                record_journal(cat, out, "undo", "undo", "", &entry.dst, &entry.hash, "ok")?;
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
            Err(e) => report.errors.push(UndoError {
                path: entry.dst.clone(),
                stage: "remove".into(),
                error: format!("{e:#}"),
            }),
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

    #[test]
    fn undo_removes_only_sift_created_copies() {
        let dir = tmpdir("undo");
        let root = dir.join("root");
        let out = dir.join("out");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.jpg"), b"same").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        fs::write(root.join("b.jpg"), b"same").unwrap();
        let mut cat = Catalog::open(&out.join(".sift").join("catalog.sqlite")).unwrap();
        let pg = crate::progress::Progress::noop();
        scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
        let plan = dedup::plan(&mut cat, &["exact".to_string()], &pg).unwrap();
        let r = apply::apply(&mut cat, &plan, &out, &pg).unwrap();
        assert_eq!(r.placed, 1);
        let dst = r.items[0].dst.clone();
        assert!(Path::new(&dst).exists());
        let u = undo(&mut cat, &out, &pg).unwrap();
        assert_eq!(u.removed, 1);
        assert_eq!(u.errors.len(), 0);
        assert!(!Path::new(&dst).exists());
        assert!(root.join("a.jpg").exists());
        assert!(root.join("b.jpg").exists());
        let u2 = undo(&mut cat, &out, &pg).unwrap();
        assert_eq!(u2.removed, 0);
        assert_eq!(u2.skipped, 1);
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }
}
