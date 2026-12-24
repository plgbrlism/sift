#![allow(non_upper_case_globals)]
use anyhow::{Context, Result};
use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::catalog::Catalog;
use crate::dedup::Plan;
use crate::progress::Progress;
use crate::scan::hash_file;

#[derive(Debug, Serialize, Default)]
pub struct ApplyError {
    pub path: String,
    pub stage: String,
    pub error: String,
}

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
    op: String,
    kind: &'a str,
    src: &'a str,
    dst: &'a str,
    hash: &'a str,
    status: &'a str,
}

pub(crate) fn locate<'a>(roots: &'a [(String, String)], src: &str) -> Option<(&'a str, PathBuf)> {
    let p = Path::new(src);
    let mut best: Option<(usize, &'a str, PathBuf)> = None;
    for (id, root) in roots {
        let rp = Path::new(root);
        if let Ok(rel) = p.strip_prefix(rp) {
            let len = rp.as_os_str().len();
            if best.as_ref().is_none_or(|(l, _, _)| len > *l) {
                best = Some((len, id.as_str(), rel.to_path_buf()));
            }
        }
    }
    best.map(|(_, id, rel)| (id, rel))
}

pub(crate) fn place(src: &Path, dst: &Path) -> Result<&'static str> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    if fs::hard_link(src, dst).is_ok() {
        return Ok("hardlinked");
    }
    let file_name = dst.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = dst.with_file_name(format!(".{file_name}.sift-tmp-{}", std::process::id()));
    let copy_res =
        fs::copy(src, &tmp).with_context(|| format!("copy {} -> {}", src.display(), tmp.display()));
    if let Err(e) = copy_res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = fs::rename(&tmp, dst) {
        let _ = fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("rename to {}", dst.display()));
    }
    Ok("copied")
}

fn same_content(a: &Path, b: &Path) -> Result<bool> {
    let sa = fs::metadata(a)?.len();
    let sb = fs::metadata(b)?.len();
    if sa != sb {
        return Ok(false);
    }
    Ok(hash_file(a)? == hash_file(b)?)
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

#[allow(clippy::too_many_arguments)]
pub(crate) fn record_journal(
    cat: &mut Catalog,
    out: &Path,
    op: &str,
    kind: &str,
    src: &str,
    dst: &str,
    hash: &str,
    status: &str,
) -> Result<()> {
    let journal_path = out.join("manifests").join("journal.jsonl");
    cat.append_journal(op, src, dst, Some(hash), status)?;
    append_jsonl(
        &journal_path,
        &JournalLine {
            ts: now_secs(),
            op: op.to_string(),
            kind,
            src,
            dst,
            hash,
            status,
        },
    )?;
    Ok(())
}

pub fn apply(
    cat: &mut Catalog,
    plan: &Plan,
    out: &Path,
    progress: &Progress,
) -> Result<ApplyReport> {
    let roots = cat.roots()?;
    let manifest_dir = out.join("manifests");
    fs::create_dir_all(&manifest_dir)?;

    let total: u64 = plan
        .groups
        .iter()
        .filter(|g| !g.review_only)
        .map(|g| g.copies.len() as u64)
        .sum();
    progress.set_phase("quarantine", total, "files");
    let mut report = ApplyReport::default();
    for group in &plan.groups {
        if group.review_only {
            continue;
        }
        report.groups += 1;
        report.copies += group.copies.len();
        for copy in &group.copies {
            progress.inc(1);
            let src = Path::new(&copy.path);
            let (root_id, rel) = match locate(&roots, &copy.path) {
                Some(v) => v,
                None => {
                    report.errors.push(ApplyError {
                        path: copy.path.clone(),
                        stage: "root".into(),
                        error: "no scan root matches this path; rescan the root first".into(),
                    });
                    continue;
                }
            };
            let dst = out
                .join("_quarantine")
                .join(&group.kind)
                .join(root_id)
                .join(&rel);
            let dst_str = dst.to_string_lossy().into_owned();

            if !src.exists() {
                report.errors.push(ApplyError {
                    path: copy.path.clone(),
                    stage: "missing".into(),
                    error: "source file not found".into(),
                });
                continue;
            }

            if dst.exists() {
                match same_content(src, &dst) {
                    Ok(true) => {
                        report.skipped += 1;
                        report.items.push(Item {
                            kind: group.kind.clone(),
                            src: copy.path.clone(),
                            dst: dst_str,
                            action: "skipped".into(),
                            status: "skipped_exists".into(),
                        });
                    }
                    Ok(false) => {
                        report.conflicts += 1;
                        report.errors.push(ApplyError {
                            path: copy.path.clone(),
                            stage: "conflict".into(),
                            error: format!("destination exists with different content: {dst_str}"),
                        });
                        report.items.push(Item {
                            kind: group.kind.clone(),
                            src: copy.path.clone(),
                            dst: dst_str,
                            action: "conflict".into(),
                            status: "error".into(),
                        });
                    }
                    Err(e) => report.errors.push(ApplyError {
                        path: copy.path.clone(),
                        stage: "compare".into(),
                        error: format!("{e:#}"),
                    }),
                }
                continue;
            }

            match place(src, &dst) {
                Ok(action) => {
                    if action == "hardlinked" {
                        report.hardlinked += 1;
                    } else {
                        report.copied += 1;
                    }
                    report.placed += 1;
                    report.bytes += copy.size;
                    let op = format!("quarantine:{}", group.kind);
                    record_journal(
                        cat,
                        out,
                        &op,
                        &group.kind,
                        &copy.path,
                        &dst_str,
                        &group.hash,
                        "ok",
                    )?;
                    report.items.push(Item {
                        kind: group.kind.clone(),
                        src: copy.path.clone(),
                        dst: dst_str,
                        action: action.into(),
                        status: "placed".into(),
                    });
                }
                Err(e) => {
                    report.errors.push(ApplyError {
                        path: copy.path.clone(),
                        stage: "place".into(),
                        error: format!("{e:#}"),
                    });
                }
            }
        }
    }

    let manifest = manifest_dir.join("dedup.apply.json");
    fs::write(
        &manifest,
        format!("{}\n", serde_json::to_string_pretty(&report)?),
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
    fn apply_quarantines_copies_idempotently_and_journals() {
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
        let plan = dedup::plan(&mut cat, &["exact".to_string()], &pg).unwrap();
        assert_eq!(plan.groups.len(), 1);
        let copy_path = plan.groups[0].copies[0].path.clone();

        let pg2 = crate::progress::Progress::noop();
        let r1 = apply(&mut cat, &plan, &out, &pg2).unwrap();
        assert_eq!(r1.placed, 1);
        assert_eq!(r1.errors.len(), 0);
        assert!(Path::new(&copy_path).exists(), "original remains");
        let placed = &r1.items[0];
        assert!(Path::new(&placed.dst).exists(), "quarantine copy exists");
        assert!(placed.dst.contains("_quarantine"));
        assert!(placed.dst.contains("exact"));
        let journal = out.join("manifests").join("journal.jsonl");
        let text = fs::read_to_string(&journal).unwrap();
        assert_eq!(text.lines().count(), 1);
        assert!(text.contains(&copy_path));
        assert!(out.join("manifests").join("dedup.apply.json").exists());

        let r2 = apply(&mut cat, &plan, &out, &pg2).unwrap();
        assert_eq!(r2.placed, 0);
        assert_eq!(r2.skipped, 1);
        assert_eq!(r2.errors.len(), 0);
        assert_eq!(fs::read_to_string(&journal).unwrap().lines().count(), 1);

        // conflicting existing destination is reported, not overwritten
        fs::remove_file(&placed.dst).unwrap();
        fs::write(&placed.dst, b"different").unwrap();
        let r3 = apply(&mut cat, &plan, &out, &pg2).unwrap();
        assert_eq!(r3.conflicts, 1);
        assert_eq!(r3.placed, 0);
        assert_eq!(fs::read(&placed.dst).unwrap(), b"different");
        assert_eq!(fs::read(&copy_path).unwrap(), b"same-bytes");

        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn similar_groups_are_not_applied() {
        let dir = tmpdir("review");
        let root = dir.join("root");
        let out = dir.join("out");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.jpg"), b"a").unwrap();
        let mut cat = Catalog::open(&out.join(".sift").join("catalog.sqlite")).unwrap();
        scan(
            &mut cat,
            std::slice::from_ref(&root),
            None,
            &crate::progress::Progress::noop(),
        )
        .unwrap();
        let plan = Plan {
            groups: vec![dedup::Group {
                kind: "similar".into(),
                hash: "x".into(),
                keeper: crate::dedup::FileRef {
                    path: root.join("a.jpg").to_string_lossy().into_owned(),
                    size: 1,
                    mtime_ns: 0,
                },
                copies: vec![crate::dedup::FileRef {
                    path: root.join("b.jpg").to_string_lossy().into_owned(),
                    size: 1,
                    mtime_ns: 0,
                }],
                review_only: true,
            }],
            ..Default::default()
        };
        let r = apply(&mut cat, &plan, &out, &crate::progress::Progress::noop()).unwrap();
        assert_eq!(r.groups, 0);
        assert_eq!(r.placed, 0);
        assert!(!out.join("_quarantine").exists());
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }
}
