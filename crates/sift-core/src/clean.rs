use anyhow::{Context, Result};
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::apply::{journal_finish, journal_finish_clean, new_op_id};
use crate::catalog::Catalog;
use crate::dedup::{self, Group, Plan};
use crate::error::{ErrorCode, ErrorRecord, coded, error_code};
use crate::fsutil;
use crate::progress::Progress;
use crate::scan::hash_file;
use crate::trash::{self, TrashCheck};

pub type CleanError = ErrorRecord;

#[derive(Debug, Serialize)]
pub struct CleanItem {
    pub kind: String,
    pub src: String,
    pub keeper: String,
    pub hash: String,
    pub size: i64,
    pub action: String,
    pub status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub trash: String,
}

#[derive(Debug, Serialize)]
pub struct CleanReport {
    pub applied: bool,
    pub groups: usize,
    pub planned: usize,
    pub moved: usize,
    pub skipped: usize,
    pub bytes_planned: i64,
    pub bytes_moved: i64,
    pub items: Vec<CleanItem>,
    pub errors: Vec<CleanError>,
    pub elapsed_ms: u128,
}

pub struct CleanOptions {
    pub plan: PathBuf,
    pub state: PathBuf,
    pub apply: bool,
}

fn validate_file(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path).with_context(|| format!("stat {}", path.display()))?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err(coded(
            ErrorCode::InvalidInput,
            format!("not a regular file: {}", path.display()),
        ));
    }
    Ok(())
}

fn catalog_hash(cat: &Catalog, path: &str) -> Result<String> {
    match cat.file_hash(path)? {
        Some(h) if !h.is_empty() => Ok(h),
        _ => Err(coded(
            ErrorCode::SourceChanged,
            format!("no catalog hash for {}; rescan first", path),
        )),
    }
}

fn copy_allowed(
    group: &Group,
    copy_path: &str,
    decisions: Option<&crate::review::Decisions>,
) -> bool {
    match decisions {
        Some(d) if d.version >= 2 => d.approved.contains(copy_path),
        Some(d) => dedup::can_auto_act(&group.kind) || d.approved.contains(copy_path),
        None => dedup::can_auto_act(&group.kind),
    }
}

/// Move verified duplicate copies from a dedup plan into the OS trash. Dry-run
/// unless `opts.apply`. Originals selected as keepers are never touched.
pub fn clean(cat: &mut Catalog, opts: &CleanOptions, progress: &Progress) -> Result<CleanReport> {
    let start = Instant::now();
    progress.check_cancel()?;
    let text = fs::read_to_string(&opts.plan)
        .with_context(|| format!("read plan {}", opts.plan.display()))?;
    let plan: Plan = serde_json::from_str(&text)
        .with_context(|| format!("parse plan {}", opts.plan.display()))?;
    dedup::validate_plan(&plan, cat)?;

    let decisions_path = opts.state.join("manifests").join("review.decisions.json");
    let decisions = if decisions_path.is_file() {
        Some(crate::review::read_decisions(&decisions_path, &plan)?)
    } else {
        None
    };
    let decisions_ref = decisions.as_ref();
    let total: u64 = plan
        .groups
        .iter()
        .map(|g| {
            g.copies
                .iter()
                .filter(|c| copy_allowed(g, &c.path, decisions_ref))
                .count() as u64
        })
        .sum();
    progress.set_phase(
        if opts.apply { "clean" } else { "clean plan" },
        total,
        "files",
    );

    let mut report = CleanReport {
        applied: opts.apply,
        groups: 0,
        planned: 0,
        moved: 0,
        skipped: 0,
        bytes_planned: 0,
        bytes_moved: 0,
        items: Vec::new(),
        errors: Vec::new(),
        elapsed_ms: 0,
    };
    let mut seen: HashSet<String> = HashSet::new();
    let run_op_id = new_op_id();

    for group in &plan.groups {
        let keeper = Path::new(&group.keeper.path);
        let mut group_used = false;
        for copy in &group.copies {
            progress.check_cancel()?;
            if !copy_allowed(group, &copy.path, decisions.as_ref()) {
                continue;
            }
            group_used = true;
            progress.inc(1);
            let src = Path::new(&copy.path);
            if !seen.insert(copy.path.clone()) {
                report.skipped += 1;
                continue;
            }
            if group.keeper.path == copy.path {
                report.errors.push(CleanError::new(
                    ErrorCode::InvalidInput,
                    "guard",
                    copy.path.clone(),
                    "copy path equals keeper path; refusing",
                ));
                continue;
            }
            if let Err(e) = validate_file(src).and_then(|_| validate_file(keeper)) {
                report.errors.push(CleanError::new(
                    error_code(&e),
                    "missing",
                    copy.path.clone(),
                    format!("{e:#}"),
                ));
                continue;
            }
            let copy_hash = match catalog_hash(cat, &copy.path).and_then(|expected| {
                let actual = hash_file(src)?;
                if actual != expected {
                    return Err(coded(
                        ErrorCode::SourceChanged,
                        "file changed since scan; rescan before clean",
                    ));
                }
                Ok(actual)
            }) {
                Ok(h) => h,
                Err(e) => {
                    report.errors.push(CleanError::new(
                        error_code(&e),
                        "hash",
                        copy.path.clone(),
                        format!("{e:#}"),
                    ));
                    continue;
                }
            };
            let keeper_hash = match catalog_hash(cat, &group.keeper.path).and_then(|expected| {
                let actual = hash_file(keeper)?;
                if actual != expected {
                    return Err(coded(
                        ErrorCode::SourceChanged,
                        "keeper changed since scan; rescan before clean",
                    ));
                }
                Ok(actual)
            }) {
                Ok(h) => h,
                Err(e) => {
                    report.errors.push(CleanError::new(
                        error_code(&e),
                        "keeper",
                        copy.path.clone(),
                        format!("{e:#}"),
                    ));
                    continue;
                }
            };
            if group.kind == "exact" && copy_hash != keeper_hash {
                report.errors.push(CleanError::new(
                    ErrorCode::SourceChanged,
                    "verify",
                    copy.path.clone(),
                    "exact duplicate content differs from keeper; plan is stale",
                ));
                continue;
            }

            report.planned += 1;
            report.bytes_planned += copy.size;

            if !opts.apply {
                report.items.push(CleanItem {
                    kind: group.kind.clone(),
                    src: copy.path.clone(),
                    keeper: group.keeper.path.clone(),
                    hash: copy_hash,
                    size: copy.size,
                    action: "planned".into(),
                    status: "planned".into(),
                    trash: String::new(),
                });
                continue;
            }

            let op = format!("clean:{}", group.kind);
            let op_id = run_op_id.clone();
            let jid = match cat
                .insert_journal_meta(&op_id, &op, &copy.path, "", &copy_hash, "", "intent")
            {
                Ok(id) => id,
                Err(e) => {
                    report.errors.push(CleanError::new(
                        error_code(&e),
                        "journal_intent",
                        copy.path.clone(),
                        format!("{e:#}"),
                    ));
                    continue;
                }
            };
            let placement = match trash::move_to_trash(src) {
                Ok(p) => p,
                Err(e) => {
                    let _ = journal_finish(
                        cat,
                        &opts.state,
                        jid,
                        &op_id,
                        &op,
                        "clean",
                        &copy.path,
                        "",
                        &copy_hash,
                        "failed",
                    );
                    report.errors.push(CleanError::new(
                        error_code(&e),
                        "trash",
                        copy.path.clone(),
                        format!("{e:#}"),
                    ));
                    continue;
                }
            };
            // Verify what landed in the trash where a path is exposed; roll back on mismatch.
            let mut verified = true;
            let mut verify_err = String::new();
            let mut verify_code = ErrorCode::SourceChanged;
            match trash::check_trashed(&placement.location, &placement.meta) {
                Ok(TrashCheck::Missing) => {
                    verified = false;
                    verify_code = ErrorCode::SourceMissing;
                    verify_err = "trashed file missing after move".into();
                }
                Ok(TrashCheck::PresentHash(h)) if h != copy_hash => {
                    verified = false;
                    verify_code = ErrorCode::SourceChanged;
                    verify_err = "trashed file hash differs from source".into();
                }
                Ok(_) => {}
                Err(e) => {
                    verified = false;
                    verify_code = error_code(&e);
                    verify_err = format!("verify trash: {e:#}");
                }
            }
            if !verified {
                if let Err(e) = trash::restore_to(&placement.location, &placement.meta, src) {
                    verify_err.push_str(&format!("; rollback failed: {e:#}"));
                }
                let _ = journal_finish(
                    cat,
                    &opts.state,
                    jid,
                    &op_id,
                    &op,
                    "clean",
                    &copy.path,
                    "",
                    &copy_hash,
                    "failed",
                );
                report.errors.push(CleanError::new(
                    verify_code,
                    "verify",
                    copy.path.clone(),
                    verify_err,
                ));
                continue;
            }
            if let Err(e) = journal_finish_clean(
                cat,
                &opts.state,
                jid,
                &op_id,
                &op,
                "clean",
                &copy.path,
                &placement.location,
                &placement.meta,
                &copy_hash,
                "ok",
            ) {
                report.errors.push(CleanError::new(
                    error_code(&e),
                    "journal_finish",
                    copy.path.clone(),
                    format!("{e:#}"),
                ));
                continue;
            }
            report.moved += 1;
            report.bytes_moved += copy.size;
            report.items.push(CleanItem {
                kind: group.kind.clone(),
                src: copy.path.clone(),
                keeper: group.keeper.path.clone(),
                hash: copy_hash,
                size: copy.size,
                action: "trashed".into(),
                status: "trashed".into(),
                trash: placement.location,
            });
        }
        if group_used {
            report.groups += 1;
        }
    }

    report.elapsed_ms = start.elapsed().as_millis();
    let manifest = opts.state.join("manifests").join("clean.json");
    fsutil::atomic_write(
        &manifest,
        format!("{}\n", serde_json::to_string_pretty(&report)?).as_bytes(),
    )?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apply::reconcile;
    use crate::dedup;
    use crate::progress::Progress;
    use crate::scan::scan;
    use crate::undo;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmpdir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sift-clean-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn setup(tag: &str) -> (PathBuf, PathBuf, PathBuf, Catalog, PathBuf) {
        let dir = tmpdir(tag);
        let root = dir.join("root");
        let out = dir.join("out");
        fs::create_dir_all(&root).unwrap();
        // unique file names per test avoid cross-test collisions in the shared OS trash
        fs::write(root.join(format!("a-{tag}.jpg")), b"same").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        fs::write(root.join(format!("b-{tag}.jpg")), b"same").unwrap();
        let mut cat = Catalog::open(&out.join(".sift").join("catalog.sqlite")).unwrap();
        let pg = Progress::noop();
        scan(&mut cat, std::slice::from_ref(&root), None, &pg).unwrap();
        let plan = dedup::plan(&mut cat, &["exact".to_string()], &dir.join("frames"), &pg).unwrap();
        let plan_path = out.join("manifests").join("dedup.plan.json");
        fsutil::atomic_write(
            &plan_path,
            serde_json::to_string_pretty(&plan).unwrap().as_bytes(),
        )
        .unwrap();
        (dir, root, out, cat, plan_path)
    }

    #[test]
    fn clean_honors_per_copy_decisions() {
        let (dir, root, out, mut cat, plan_path) = setup("decisions");
        let pg = Progress::noop();
        let text = fs::read_to_string(&plan_path).unwrap();
        let plan: crate::dedup::Plan = serde_json::from_str(&text).unwrap();
        let group = &plan.groups[0];
        let id = crate::review::group_id(group);
        let decisions = serde_json::json!({
            "version": 3,
            "plan_digest": plan.digest,
            "groups": [{
                "id": id,
                "kind": group.kind,
                "keeper": group.keeper.path,
                "copies": group.copies.iter().map(|c| c.path.clone()).collect::<Vec<_>>(),
                "decision": "",
                "remove": []
            }]
        });
        fsutil::atomic_write(
            &out.join("manifests").join("review.decisions.json"),
            serde_json::to_string_pretty(&decisions).unwrap().as_bytes(),
        )
        .unwrap();
        let dry = clean(
            &mut cat,
            &CleanOptions {
                plan: plan_path.clone(),
                state: out.clone(),
                apply: false,
            },
            &pg,
        )
        .unwrap();
        assert_eq!(dry.planned, 0);
        assert!(root.join("a-decisions.jpg").exists());
        assert!(root.join("b-decisions.jpg").exists());
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn non_exact_groups_require_approval_for_clean() {
        for kind in ["creation", "resized", "similar", "video"] {
            let (dir, root, out, mut cat, plan_path) = setup(&format!("approval-{kind}"));
            let mut plan: crate::dedup::Plan =
                serde_json::from_str(&fs::read_to_string(&plan_path).unwrap()).unwrap();
            plan.groups[0].kind = kind.into();
            plan.kinds = vec![kind.into()];
            let mut roots: Vec<String> = cat.roots().unwrap().into_iter().map(|(_, p)| p).collect();
            roots.sort();
            plan.seal(roots);
            fsutil::atomic_write(
                &plan_path,
                serde_json::to_string_pretty(&plan).unwrap().as_bytes(),
            )
            .unwrap();
            let group = &plan.groups[0];
            let copy = group.copies[0].path.clone();
            let pg = Progress::noop();
            let dry = clean(
                &mut cat,
                &CleanOptions {
                    plan: plan_path.clone(),
                    state: out.clone(),
                    apply: false,
                },
                &pg,
            )
            .unwrap();
            assert_eq!(dry.planned, 0, "{kind} must require review");
            assert!(Path::new(&copy).exists());

            let decisions = serde_json::json!({
                "version": 3,
                "plan_digest": plan.digest,
                "groups": [{
                    "id": crate::review::group_id(group),
                    "kind": kind,
                    "keeper": group.keeper.path,
                    "copies": [copy],
                    "decision": "",
                    "remove": [copy]
                }]
            });
            fs::write(
                out.join("manifests").join("review.decisions.json"),
                serde_json::to_string(&decisions).unwrap(),
            )
            .unwrap();
            let dry = clean(
                &mut cat,
                &CleanOptions {
                    plan: plan_path,
                    state: out,
                    apply: false,
                },
                &pg,
            )
            .unwrap();
            assert_eq!(dry.planned, 1, "{kind} approved copy should be planned");
            assert!(root.exists());
            drop(cat);
            fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn clean_rejects_edited_plan() {
        let (dir, _root, out, mut cat, plan_path) = setup("edited");
        let mut plan: crate::dedup::Plan =
            serde_json::from_str(&fs::read_to_string(&plan_path).unwrap()).unwrap();
        plan.groups[0].review_only = true;
        fsutil::atomic_write(
            &plan_path.clone(),
            serde_json::to_string_pretty(&plan).unwrap().as_bytes(),
        )
        .unwrap();
        let pg = Progress::noop();
        let err = clean(
            &mut cat,
            &CleanOptions {
                plan: plan_path,
                state: out,
                apply: false,
            },
            &pg,
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("digest mismatch"), "{err:#}");
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn clean_dry_run_then_apply_then_undo_restores() {
        let (dir, root, out, mut cat, plan_path) = setup("apply");
        let pg = Progress::noop();
        let dry = clean(
            &mut cat,
            &CleanOptions {
                plan: plan_path.clone(),
                state: out.clone(),
                apply: false,
            },
            &pg,
        )
        .unwrap();
        assert_eq!(dry.planned, 1);
        assert_eq!(dry.moved, 0);
        assert_eq!(dry.bytes_planned, 4);
        assert_eq!(dry.bytes_moved, 0);
        let a = root.join("a-apply.jpg");
        let b = root.join("b-apply.jpg");
        assert!(a.exists());
        assert!(b.exists());

        let rep = clean(
            &mut cat,
            &CleanOptions {
                plan: plan_path,
                state: out.clone(),
                apply: true,
            },
            &pg,
        )
        .unwrap();
        assert_eq!(rep.moved, 1);
        assert_eq!(rep.bytes_moved, 4);
        assert_eq!(rep.errors.len(), 0);
        assert!(a.exists(), "keeper untouched");
        assert!(!b.exists(), "duplicate moved");
        assert_eq!(rep.items[0].action, "trashed");
        #[cfg(not(target_os = "windows"))]
        assert!(
            Path::new(&rep.items[0].trash).exists(),
            "copy sits in trash"
        );

        let u = undo::undo(&mut cat, &out, &out, &pg).unwrap();
        assert_eq!(u.restored, 1);
        assert_eq!(u.removed, 0);
        assert_eq!(u.errors.len(), 0);
        assert!(a.exists());
        assert!(b.exists());
        assert_eq!(fs::read(&b).unwrap(), b"same");
        #[cfg(not(target_os = "windows"))]
        assert!(!Path::new(&rep.items[0].trash).exists());

        let u2 = undo::undo(&mut cat, &out, &out, &pg).unwrap();
        assert_eq!(u2.restored, 0);
        assert_eq!(u2.errors.len(), 0);
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn clean_refuses_file_changed_since_scan() {
        let (dir, root, out, mut cat, plan_path) = setup("changed");
        let a = root.join("a-changed.jpg");
        let b = root.join("b-changed.jpg");
        fs::write(&b, b"changed-after-scan").unwrap();
        let pg = Progress::noop();
        let rep = clean(
            &mut cat,
            &CleanOptions {
                plan: plan_path,
                state: out.clone(),
                apply: true,
            },
            &pg,
        )
        .unwrap();
        assert_eq!(rep.planned, 0);
        assert_eq!(rep.moved, 0);
        assert_eq!(rep.errors.len(), 1);
        assert_eq!(rep.errors[0].stage, "hash");
        assert_eq!(fs::read(&b).unwrap(), b"changed-after-scan");
        assert!(a.exists());
        assert!(cat.journal_entries().unwrap().is_empty());
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn clean_reconcile_rolls_back_unfinished_intent() {
        let (dir, root, out, mut cat, _plan_path) = setup("rollback");
        let b = root.join("b-rollback.jpg");
        fs::write(&b, b"rollback-unique").unwrap();
        let b_str = b.to_string_lossy().into_owned();
        let hash = hash_file(&b).unwrap();
        let moved = trash::move_to_trash(&b).unwrap();
        assert!(!b.exists());
        cat.insert_journal_meta(
            "op-rollback",
            "clean:exact",
            &b_str,
            "",
            &hash,
            "",
            "intent",
        )
        .unwrap();
        let rep = reconcile(&mut cat, &out).unwrap();
        assert_eq!(rep.failed, 1);
        assert_eq!(rep.adopted, 0);
        assert!(b.exists(), "unfinished clean is rolled back");
        assert_eq!(hash_file(&b).unwrap(), hash);
        assert!(cat.journal_intents().unwrap().is_empty());
        assert!(cat.journal_entries().unwrap().is_empty());
        assert!(!Path::new(&moved.location).exists());
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn undo_clean_refuses_occupied_original_and_retries_after_clear() {
        let (dir, root, out, mut cat, plan_path) = setup("occupied");
        let b = root.join("b-occupied.jpg");
        let pg = Progress::noop();
        let rep = clean(
            &mut cat,
            &CleanOptions {
                plan: plan_path,
                state: out.clone(),
                apply: true,
            },
            &pg,
        )
        .unwrap();
        assert_eq!(rep.moved, 1);
        fs::write(&b, b"user-new-file").unwrap();
        let u = undo::undo(&mut cat, &out, &out, &pg).unwrap();
        assert_eq!(u.restored, 0);
        assert_eq!(u.errors.len(), 1);
        assert_eq!(u.errors[0].stage, "restore_conflict");
        assert_eq!(fs::read(&b).unwrap(), b"user-new-file");
        fs::remove_file(&b).unwrap();
        let u2 = undo::undo(&mut cat, &out, &out, &pg).unwrap();
        assert_eq!(u2.restored, 1);
        assert_eq!(fs::read(&b).unwrap(), b"same");
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }
}
