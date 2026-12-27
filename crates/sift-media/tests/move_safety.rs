use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use sift_media_core::catalog::Catalog;
use sift_media_core::dedup::{FileRef, Group, Plan};
use sift_media_core::review;
use sift_media_core::signature::Signature;
use walkdir::WalkDir;

static SEQ: AtomicU64 = AtomicU64::new(0);

struct Sandbox {
    dir: PathBuf,
    root: PathBuf,
    out: PathBuf,
    data: PathBuf,
    cache: PathBuf,
}

impl Sandbox {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "sift-move-safety-{tag}-{}-{nanos}-{seq}",
            std::process::id()
        ));
        let root = dir.join("root");
        let out = dir.join("out");
        let data = dir.join("data");
        let cache = dir.join("cache");
        fs::create_dir_all(&root).unwrap();
        Self {
            dir,
            root,
            out,
            data,
            cache,
        }
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_sift"));
        c.arg("--out")
            .arg(&self.out)
            .arg("--data-dir")
            .arg(&self.data)
            .arg("--cache-dir")
            .arg(&self.cache)
            .args(["--progress", "never"])
            .args(args);
        c
    }

    fn run(&self, args: &[&str]) -> Output {
        self.cmd(args).output().unwrap()
    }

    fn ok(&self, args: &[&str]) -> Output {
        let out = self.run(args);
        assert!(
            out.status.success(),
            "sift {:?} failed: {}\n{}",
            args,
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        );
        out
    }

    fn run_failpoint(&self, failpoint: &str, args: &[&str]) -> Output {
        self.cmd(args)
            .env("SIFT_TEST_FAILPOINT", failpoint)
            .output()
            .unwrap()
    }

    fn root_arg(&self) -> String {
        self.root.to_string_lossy().into_owned()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn files(dir: &Path) -> Vec<PathBuf> {
    if !dir.exists() {
        return Vec::new();
    }
    let mut out: Vec<PathBuf> = WalkDir::new(dir)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| e.path().to_path_buf())
        .collect();
    out.sort();
    out
}

fn only_file(dir: &Path) -> PathBuf {
    let f = files(dir);
    assert_eq!(
        f.len(),
        1,
        "expected one file under {}, got {:?}",
        dir.display(),
        f
    );
    f[0].clone()
}

fn write_dated(root: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let p = root.join(name);
    fs::write(&p, bytes).unwrap();
    p
}

#[test]
fn collision_never_overwrites_existing_destination() {
    let s = Sandbox::new("collision");
    let src = write_dated(&s.root, "IMG_20240101_011233.jpg", b"first");
    s.ok(&["scan", &s.root_arg()]);
    s.ok(&["dates", "--apply"]);
    assert!(!src.exists(), "move should remove source");
    let dst = only_file(&s.out.join("Dates").join("2024-01").join("week-1"));
    assert_eq!(fs::read(&dst).unwrap(), b"first");

    fs::write(&src, b"second").unwrap();
    s.ok(&["scan", &s.root_arg()]);
    s.ok(&["dates", "--apply"]);
    assert_eq!(fs::read(&dst).unwrap(), b"first", "destination overwritten");
    assert!(!src.exists(), "source should move to collision-free name");
    let placed = files(&s.out);
    assert_eq!(
        placed.len(),
        2,
        "collision should keep both files: {placed:?}"
    );
    let renamed = placed
        .iter()
        .find(|p| *p != &dst)
        .expect("second destination missing");
    assert_eq!(fs::read(renamed).unwrap(), b"second");
    assert!(
        renamed
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("IMG_20240101_011233-"),
        "unexpected collision name: {}",
        renamed.display()
    );
}

#[test]
fn week_sort_uses_numeric_month_and_undo_restores() {
    let s = Sandbox::new("week");
    let src = write_dated(&s.root, "IMG_20240101_011233.jpg", b"week");
    s.ok(&["scan", &s.root_arg()]);
    s.ok(&["dates", "--apply"]);
    let dst = s
        .out
        .join("Dates")
        .join("2024-01")
        .join("week-1")
        .join("IMG_20240101_011233.jpg");
    assert!(!src.exists());
    assert_eq!(fs::read(&dst).unwrap(), b"week");
    s.ok(&["undo"]);
    assert_eq!(fs::read(&src).unwrap(), b"week");
    assert!(!dst.exists());
}

#[test]
fn week_sort_resets_per_month_with_week_five() {
    let s = Sandbox::new("weekmonth");
    write_dated(&s.root, "IMG_20260131_120000.jpg", b"jan31");
    write_dated(&s.root, "IMG_20260201_120000.jpg", b"feb01");
    s.ok(&["scan", &s.root_arg()]);
    s.ok(&["dates", "--granularity", "week", "--apply"]);
    let jan = s
        .out
        .join("Dates")
        .join("2026-01")
        .join("week-5")
        .join("IMG_20260131_120000.jpg");
    let feb = s
        .out
        .join("Dates")
        .join("2026-02")
        .join("week-1")
        .join("IMG_20260201_120000.jpg");
    assert_eq!(fs::read(&jan).unwrap(), b"jan31");
    assert_eq!(fs::read(&feb).unwrap(), b"feb01");
    assert_eq!(files(&s.root).len(), 0);
}

#[test]
fn flat_layout_defaults_and_preserve_keeps_source_tree() {
    let s = Sandbox::new("layouts");
    let sub = s.root.join("nested");
    fs::create_dir_all(&sub).unwrap();
    let src = sub.join("IMG_20240505_140000.jpg");
    fs::write(&src, b"layout").unwrap();
    s.ok(&["scan", &s.root_arg()]);
    s.ok(&["dates", "--apply"]);
    let flat = s
        .out
        .join("Dates")
        .join("2024-05")
        .join("week-1")
        .join("IMG_20240505_140000.jpg");
    assert_eq!(fs::read(&flat).unwrap(), b"layout");
    assert!(!src.exists());

    s.ok(&["undo"]);
    assert!(src.exists());
    s.ok(&["dates", "--layout", "preserve", "--apply"]);
    let preserved = s
        .out
        .join("Dates")
        .join("2024-05")
        .join("week-1")
        .join("root")
        .join("nested")
        .join("IMG_20240505_140000.jpg");
    assert_eq!(fs::read(&preserved).unwrap(), b"layout");
    assert!(!src.exists());
    assert!(!flat.exists());
}

#[test]
fn flat_layout_disambiguates_same_name_in_one_bucket() {
    let s = Sandbox::new("flatcollision");
    let a_dir = s.root.join("a");
    let b_dir = s.root.join("b");
    fs::create_dir_all(&a_dir).unwrap();
    fs::create_dir_all(&b_dir).unwrap();
    fs::write(a_dir.join("IMG_20240101_011233.jpg"), b"a").unwrap();
    fs::write(b_dir.join("IMG_20240101_011233.jpg"), b"b").unwrap();
    s.ok(&["scan", &s.root_arg()]);
    s.ok(&["dates", "--apply"]);
    let placed = files(&s.out.join("Dates").join("2024-01").join("week-1"));
    assert_eq!(placed.len(), 2, "{placed:?}");
    let mut contents: Vec<Vec<u8>> = placed.iter().map(|p| fs::read(p).unwrap()).collect();
    contents.sort();
    assert_eq!(contents, vec![b"a".to_vec(), b"b".to_vec()]);
    assert_eq!(
        files(&s.root).len(),
        0,
        "both sources should move to unique destinations"
    );
}

#[test]
fn changed_source_is_revalidated_and_not_moved() {
    let s = Sandbox::new("changed");
    let src = write_dated(&s.root, "IMG_20240202_101010.jpg", b"scanned");
    s.ok(&["scan", &s.root_arg()]);
    fs::write(&src, b"changed-after-scan").unwrap();
    let _ = s.run(&["dates", "--apply"]);
    assert_eq!(fs::read(&src).unwrap(), b"changed-after-scan");
    assert!(
        files(&s.out).is_empty(),
        "changed source was moved: {:?}",
        files(&s.out)
    );
}

#[cfg(unix)]
#[test]
fn symlink_source_is_not_followed_or_moved() {
    let s = Sandbox::new("symlink");
    let real = write_dated(&s.root, "IMG_20240303_120000.jpg", b"real");
    let link = s.root.join("IMG_20240304_120000.jpg");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    s.ok(&["scan", &s.root_arg()]);
    s.ok(&["dates", "--apply"]);
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink(),
        "symlink was modified"
    );
    assert!(!real.exists(), "real file should move");
    assert_eq!(
        files(&s.out).len(),
        1,
        "symlink must not be placed as media"
    );
}

#[test]
fn out_inside_root_is_allowed_with_exclusion() {
    let s = Sandbox::new("inplace");
    let out = s.root.join("sorted");
    let src = write_dated(&s.root, "IMG_20240404_130000.jpg", b"inplace");
    let run = |args: &[&str]| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_sift"));
        c.arg("--out")
            .arg(&out)
            .arg("--data-dir")
            .arg(&s.data)
            .arg("--cache-dir")
            .arg(&s.cache)
            .args(["--progress", "never"])
            .args(args);
        let o = c.output().unwrap();
        assert!(
            o.status.success(),
            "sift {:?} failed: {}\n{}",
            args,
            String::from_utf8_lossy(&o.stderr),
            String::from_utf8_lossy(&o.stdout)
        );
        o
    };
    let expected = out
        .join("Dates")
        .join("2024-04")
        .join("week-1")
        .join("IMG_20240404_130000.jpg");
    run(&["scan", &s.root_arg()]);
    run(&["dates", "--apply"]);
    assert!(!src.exists(), "source should move into out");
    assert_eq!(files(&out), vec![expected.clone()]);
    run(&["scan", &s.root_arg()]);
    run(&["dates", "--apply"]);
    assert_eq!(
        files(&out),
        vec![expected],
        "output tree was rescanned, nested, or duplicated"
    );
}

#[test]
fn dedup_apply_then_dates_skips_staged_output_and_replan_ignores_it() {
    let s = Sandbox::new("postapply");
    let a = write_dated(&s.root, "a.jpg", b"same");
    std::thread::sleep(std::time::Duration::from_millis(10));
    write_dated(&s.root, "b.jpg", b"same");
    s.ok(&["scan", &s.root_arg()]);
    s.ok(&["dedup", "plan", "--kinds", "exact"]);
    s.ok(&["dedup", "apply", "--apply", "--json"]);
    assert!(a.exists());
    assert_eq!(files(&s.out.join("Duplicates/Staged")).len(), 1);

    let out = s.run(&["dates", "--apply", "--json"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "staged output must be skipped, not an error: {}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(env["ok"], true);
    assert_eq!(env["errors"].as_array().unwrap().len(), 0);

    let pack = s.run(&["dedup", "plan", "--kinds", "exact", "--json"]);
    assert_eq!(
        pack.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&pack.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&pack.stdout).unwrap();
    assert_eq!(env["data"]["groups"].as_array().unwrap().len(), 0);
}

#[cfg(unix)]
#[test]
fn symlinked_out_path_canonicalizes_consistently() {
    let s = Sandbox::new("symlinkout");
    let alias = s.dir.join("alias-root");
    std::os::unix::fs::symlink(&s.root, &alias).unwrap();
    let out = alias.join("sorted");
    let src = write_dated(&s.root, "IMG_20240404_130000.jpg", b"inplace");
    let run = |args: &[&str]| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_sift"));
        c.arg("--out")
            .arg(&out)
            .arg("--data-dir")
            .arg(&s.data)
            .arg("--cache-dir")
            .arg(&s.cache)
            .args(["--progress", "never"])
            .args(args);
        let o = c.output().unwrap();
        assert!(
            o.status.success(),
            "sift {:?} failed: {}\n{}",
            args,
            String::from_utf8_lossy(&o.stderr),
            String::from_utf8_lossy(&o.stdout)
        );
        o
    };
    run(&["scan", &s.root_arg()]);
    run(&["dates", "--apply"]);
    assert!(!src.exists());
    let real_out = s.root.join("sorted");
    let expected = real_out
        .join("Dates")
        .join("2024-04")
        .join("week-1")
        .join("IMG_20240404_130000.jpg");
    assert_eq!(files(&real_out), vec![expected.clone()]);
    run(&["scan", &s.root_arg()]);
    run(&["dates", "--apply"]);
    assert_eq!(files(&real_out), vec![expected]);
}

#[test]
fn undo_after_user_edits_refuses_and_preserves_edit() {
    let s = Sandbox::new("undoedit");
    let src = write_dated(&s.root, "IMG_20240505_140000.jpg", b"original");
    s.ok(&["scan", &s.root_arg()]);
    s.ok(&["dates", "--apply"]);
    assert!(!src.exists(), "source should move");
    let dst = only_file(&s.out);
    fs::write(&dst, b"user-edited").unwrap();
    let _ = s.run(&["undo"]);
    assert_eq!(fs::read(&dst).unwrap(), b"user-edited");
    assert!(!src.exists(), "undo overwrote or restored over edited file");
}

#[test]
fn crash_at_intent_and_move_steps_recovers_without_data_loss() {
    for failpoint in ["intent_before_move", "move_before_commit"] {
        let s = Sandbox::new(failpoint);
        let src = write_dated(&s.root, "IMG_20240606_150000.jpg", b"crash-data");
        s.ok(&["scan", &s.root_arg()]);
        let crashed = s.run_failpoint(failpoint, &["dates", "--apply"]);
        assert!(
            !crashed.status.success(),
            "failpoint {failpoint} did not interrupt apply"
        );
        // any next command runs startup reconcile
        s.ok(&["status"]);
        let src_exists = src.exists();
        let dst_files = files(&s.out);
        assert!(
            src_exists ^ !dst_files.is_empty(),
            "failpoint {failpoint}: expected file in exactly one location, src={src_exists}, dst={dst_files:?}"
        );
        if src_exists {
            assert_eq!(fs::read(&src).unwrap(), b"crash-data");
        } else {
            let dst = only_file(&s.out);
            assert_eq!(fs::read(&dst).unwrap(), b"crash-data");
        }
        s.ok(&["undo"]);
        assert_eq!(fs::read(&src).unwrap(), b"crash-data");
        assert!(files(&s.out).is_empty(), "undo left moved file behind");
    }
}

#[test]
fn disk_full_during_move_keeps_source_and_leaves_no_partial_file() {
    let s = Sandbox::new("diskfull");
    let src = write_dated(&s.root, "IMG_20240707_160000.jpg", b"disk-full-data");
    s.ok(&["scan", &s.root_arg()]);
    let out = s.run_failpoint("copy_write_enospc", &["dates", "--apply"]);
    assert!(!out.status.success(), "disk-full failpoint did not fail");
    assert_eq!(fs::read(&src).unwrap(), b"disk-full-data");
    assert!(
        files(&s.out).is_empty(),
        "partial destination left: {:?}",
        files(&s.out)
    );
    assert!(
        files(&s.cache)
            .iter()
            .all(|p| !p.to_string_lossy().contains(".sift-tmp-")),
        "tmp leaked"
    );
}

#[test]
fn lock_blocks_second_process_before_catalog_open() {
    let s = Sandbox::new("lock");
    let _lock = sift_media_core::lock::DataDirLock::acquire(&s.data).unwrap();
    let out = s.run(&["scan", &s.root_arg()]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("catalog busy"), "{stderr}");
    assert!(
        !s.data.join("catalog.sqlite").exists(),
        "catalog opened while data-dir lock held"
    );
    drop(_lock);
    s.ok(&["scan", &s.root_arg()]);
}

#[test]
fn crash_between_db_commit_and_jsonl_append_repairs_on_startup() {
    let s = Sandbox::new("jsonlcrash");
    let src = write_dated(&s.root, "IMG_20240101_011233.jpg", b"journal-data");
    s.ok(&["scan", &s.root_arg()]);
    let crashed = s.run_failpoint("journal_before_jsonl", &["dates", "--apply"]);
    assert!(
        !crashed.status.success(),
        "journal failpoint did not interrupt apply"
    );
    assert!(!src.exists(), "move committed before jsonl append");
    assert_eq!(files(&s.out).len(), 1);
    let journal = s.data.join("manifests").join("journal.jsonl");
    assert!(
        !journal.exists(),
        "jsonl should not have been appended before crash"
    );

    // startup recovery runs before status/audit; status triggers repair
    s.ok(&["status"]);
    let text = fs::read_to_string(&journal).unwrap();
    assert_eq!(text.lines().count(), 1, "{text}");
    let line: serde_json::Value = serde_json::from_str(text.trim()).unwrap();
    assert_eq!(line["status"], "ok");
    assert_eq!(line["op"], "move:dates:2024-01-W01");
    assert_eq!(line["kind"], "2024-01-W01");

    s.ok(&["undo"]);
    assert_eq!(fs::read(&src).unwrap(), b"journal-data");
    assert!(files(&s.out).is_empty());
}

#[test]
fn partial_undo_batches_resume_and_second_undo_is_noop() {
    let s = Sandbox::new("partialundo");
    let count = 260usize;
    for i in 0..count {
        write_dated(
            &s.root,
            &format!("IMG_20240101_011233_{i:03}.jpg"),
            format!("undo-data-{i}").as_bytes(),
        );
    }
    s.ok(&["scan", &s.root_arg()]);
    s.ok(&["dates", "--apply"]);
    assert_eq!(files(&s.root).len(), 0);
    assert_eq!(files(&s.out).len(), count);

    let crashed = s.run_failpoint("journal_before_jsonl", &["undo"]);
    assert!(
        !crashed.status.success(),
        "partial undo failpoint did not crash"
    );
    assert_eq!(
        files(&s.root).len(),
        256,
        "first undo batch should restore 256 files"
    );
    assert_eq!(files(&s.out).len(), count - 256);

    // next startup repairs jsonl from committed rows before history is exposed
    s.ok(&["status"]);
    let journal = s.data.join("manifests").join("journal.jsonl");
    let text = fs::read_to_string(&journal).unwrap();
    assert_eq!(text.lines().count(), 516, "repaired journal line count");
    assert!(
        text.lines()
            .all(|l| serde_json::from_str::<serde_json::Value>(l).is_ok())
    );

    // rerun undo finishes remaining 4 entries only
    s.ok(&["undo"]);
    assert_eq!(files(&s.root).len(), count);
    assert_eq!(files(&s.out).len(), 0);
    for i in 0..count {
        let p = s.root.join(format!("IMG_20240101_011233_{i:03}.jpg"));
        assert_eq!(fs::read(&p).unwrap(), format!("undo-data-{i}").as_bytes());
    }
    s.ok(&["status"]);
    let text = fs::read_to_string(&journal).unwrap();
    assert_eq!(text.lines().count(), 520);
    let lines: Vec<serde_json::Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(
        lines
            .iter()
            .filter(|v| v["op"]
                .as_str()
                .is_some_and(|op| op.starts_with("move:dates:")))
            .all(|v| v["status"] == "restored")
    );

    // running undo twice is a no-op with no errors
    let out = s.run(&["undo", "--json"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(env["ok"], true);
    assert_eq!(env["data"]["restored"], 0);
    assert_eq!(env["data"]["removed"], 0);
    assert_eq!(env["data"]["errors"].as_array().unwrap().len(), 0);
    assert_eq!(fs::read_to_string(&journal).unwrap().lines().count(), 520);
}

#[test]
fn dedup_dup_moves_to_duplicates_and_undo_restores() {
    let s = Sandbox::new("staging");
    let a = write_dated(&s.root, "a.jpg", b"same");
    std::thread::sleep(std::time::Duration::from_millis(10));
    let b = write_dated(&s.root, "b.jpg", b"same");
    s.ok(&["scan", &s.root_arg()]);
    s.ok(&["dedup", "plan", "--kinds", "exact"]);
    s.ok(&["dedup", "apply", "--apply", "--json"]);
    assert!(a.exists(), "keeper must stay");
    assert!(!b.exists(), "duplicate should move to staging");
    let staged = files(&s.out.join("Duplicates/Staged"));
    assert_eq!(staged.len(), 1);
    assert_eq!(fs::read(&staged[0]).unwrap(), b"same");
    s.ok(&["undo"]);
    assert!(a.exists());
    assert_eq!(fs::read(&b).unwrap(), b"same");
    assert!(files(&s.out.join("Duplicates/Staged")).is_empty());
}

#[test]
fn review_approved_copy_is_skipped_by_dates_and_staged_by_dedup() {
    let s = Sandbox::new("review");
    write_dated(&s.root, "IMG_20240808_170000.jpg", b"keeper-data");
    write_dated(&s.root, "IMG_20240809_170000.jpg", b"copy-data");
    s.ok(&["scan", &s.root_arg()]);
    fs::create_dir_all(s.data.join("manifests")).unwrap();
    let cat = Catalog::open(&s.data.join("catalog.sqlite")).unwrap();
    let rows = cat.dedup_rows().unwrap();
    let row_a = rows
        .iter()
        .find(|r| r.path.ends_with("IMG_20240808_170000.jpg"))
        .unwrap();
    let row_b = rows
        .iter()
        .find(|r| r.path.ends_with("IMG_20240809_170000.jpg"))
        .unwrap();
    let mut roots: Vec<String> = cat.roots().unwrap().into_iter().map(|(_, p)| p).collect();
    roots.sort();
    let mut plan = Plan {
        kinds: vec!["similar".into()],
        groups: vec![Group {
            kind: "similar".into(),
            hash: "x".into(),
            keeper: FileRef {
                path: row_a.path.clone(),
                size: row_a.size,
                mtime_ns: row_a.mtime_ns,
                hash: row_a.hash.clone(),
            },
            copies: vec![FileRef {
                path: row_b.path.clone(),
                size: row_b.size,
                mtime_ns: row_b.mtime_ns,
                hash: row_b.hash.clone(),
            }],
            review_only: true,
        }],
        ..Default::default()
    };
    plan.seal(roots);
    let id = review::group_id(&plan.groups[0]);
    let keeper = plan.groups[0].keeper.path.clone();
    let copy = plan.groups[0].copies[0].path.clone();
    let plan_digest = plan.digest.clone();
    drop(cat);
    fs::write(
        s.data.join("manifests").join("dedup.plan.json"),
        serde_json::to_string(&plan).unwrap(),
    )
    .unwrap();
    let decisions = serde_json::json!({
        "version": 4,
        "plan_digest": plan_digest,
        "groups": [{
            "id": id,
            "kind": "similar",
            "keeper": keeper,
            "copies": [copy],
            "states": [{"path": copy, "state": "remove"}]
        }]
    });
    fs::write(
        s.data.join("manifests").join("review.decisions.json"),
        serde_json::to_string(&decisions).unwrap(),
    )
    .unwrap();

    s.ok(&["dates", "--apply"]);
    let a = Path::new(&keeper);
    let b = Path::new(&copy);
    assert!(!a.exists(), "keeper should move to dates");
    assert!(b.exists(), "approved duplicate should be skipped by dates");
    assert_eq!(files(&s.out).len(), 1);
    s.ok(&["undo"]);
    assert!(a.exists());

    s.ok(&["dedup", "apply", "--apply"]);
    assert!(a.exists());
    assert!(!b.exists(), "approved duplicate should move to staging");
    let staged = files(&s.out.join("Duplicates/Staged"));
    assert_eq!(staged.len(), 1);
    assert_eq!(fs::read(&staged[0]).unwrap(), b"copy-data");
    s.ok(&["undo"]);
    assert_eq!(fs::read(b).unwrap(), b"copy-data");
}

#[test]
fn same_size_and_mtime_source_mutation_is_caught() {
    let s = Sandbox::new("samestat");
    let src = write_dated(&s.root, "IMG_20240505_140000.jpg", b"original");
    s.ok(&["scan", &s.root_arg()]);
    let before = fs::metadata(&src).unwrap();
    let mtime = before.modified().unwrap();
    fs::write(&src, b"modified").unwrap();
    let f = fs::OpenOptions::new().write(true).open(&src).unwrap();
    f.set_times(fs::FileTimes::new().set_modified(mtime))
        .unwrap();
    drop(f);
    let after = fs::metadata(&src).unwrap();
    assert_eq!(after.len(), before.len());
    assert_eq!(after.modified().unwrap(), mtime);

    let out = s.run(&["dates", "--apply", "--json"]);
    assert_eq!(out.status.code(), Some(3), "partial report expected");
    let env: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(env["ok"], false);
    assert_eq!(env["errors"][0]["code"], "source_changed");
    assert_eq!(fs::read(&src).unwrap(), b"modified");
    assert!(files(&s.out).is_empty());
}

#[test]
fn destination_race_has_a_single_winner() {
    let s = Sandbox::new("race");
    let src = write_dated(&s.root, "IMG_20240808_170000.jpg", b"race-data");
    let data_a = s.dir.join("data-a");
    let cache_a = s.dir.join("cache-a");
    let data_b = s.dir.join("data-b");
    let cache_b = s.dir.join("cache-b");
    let bin = env!("CARGO_BIN_EXE_sift");
    for (data, cache) in [(&data_a, &cache_a), (&data_b, &cache_b)] {
        let out = Command::new(bin)
            .arg("--out")
            .arg(&s.out)
            .arg("--data-dir")
            .arg(data)
            .arg("--cache-dir")
            .arg(cache)
            .args(["--progress", "never", "scan"])
            .arg(s.root_arg())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let spawn = |data: &Path, cache: &Path| {
        Command::new(bin)
            .arg("--out")
            .arg(&s.out)
            .arg("--data-dir")
            .arg(data)
            .arg("--cache-dir")
            .arg(cache)
            .args(["--progress", "never", "dates", "--apply", "--json"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let h1 = spawn(&data_a, &cache_a);
    let h2 = spawn(&data_b, &cache_b);
    let o1 = h1.wait_with_output().unwrap();
    let o2 = h2.wait_with_output().unwrap();
    let reports: Vec<(bool, serde_json::Value)> = [&o1, &o2]
        .into_iter()
        .map(|o| {
            let env: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| {
                panic!(
                    "invalid JSON from racer: {e}\nstdout: {}\nstderr: {}",
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                )
            });
            (o.status.success(), env)
        })
        .collect();
    let winners = reports
        .iter()
        .filter(|(_, env)| env["data"]["placed"].as_u64() == Some(1))
        .count();
    assert_eq!(
        winners, 1,
        "exactly one racer should place the file: {reports:?}"
    );
    for (ok, env) in &reports {
        if !*ok {
            let code = env["errors"][0]["code"].as_str().unwrap_or("");
            assert!(
                matches!(code, "source_missing" | "conflict"),
                "unexpected loser error: {env}"
            );
        }
    }
    assert!(!src.exists(), "winner should move the source");
    let staged = files(&s.out);
    assert_eq!(staged.len(), 1, "{staged:?}");
    assert_eq!(fs::read(&staged[0]).unwrap(), b"race-data");
    assert!(
        WalkDir::new(&s.out)
            .into_iter()
            .filter_map(Result::ok)
            .all(|e| !e.file_name().to_string_lossy().contains(".sift-tmp-")),
        "temp file leaked after race"
    );
}

#[test]
fn copy_fallback_verifies_copied_content_before_unlinking() {
    let s = Sandbox::new("copyok");
    let src = write_dated(&s.root, "IMG_20240909_180000.jpg", b"copy-data");
    s.ok(&["scan", &s.root_arg()]);
    let out = s.run_failpoint("copy_ok", &["dates", "--apply", "--json"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(env["ok"], true);
    assert_eq!(env["data"]["copied"], 1);
    assert!(!src.exists());
    let moved = only_file(&s.out);
    assert_eq!(fs::read(&moved).unwrap(), b"copy-data");
    assert!(
        WalkDir::new(&s.out)
            .into_iter()
            .filter_map(Result::ok)
            .all(|e| !e.file_name().to_string_lossy().contains(".sift-tmp-"))
    );
}

#[test]
fn copy_hash_mismatch_keeps_source_and_removes_partial() {
    let s = Sandbox::new("copybad");
    let src = write_dated(&s.root, "IMG_20241010_190000.jpg", b"copy-data");
    s.ok(&["scan", &s.root_arg()]);
    let out = s.run_failpoint("copy_corrupt_tmp", &["dates", "--apply", "--json"]);
    assert_eq!(out.status.code(), Some(3), "partial report expected");
    let env: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(env["ok"], false);
    assert_eq!(env["errors"][0]["code"], "source_changed");
    assert_eq!(fs::read(&src).unwrap(), b"copy-data");
    assert!(files(&s.out).is_empty(), "destination left behind");
    assert!(
        WalkDir::new(&s.out)
            .into_iter()
            .filter_map(Result::ok)
            .all(|e| !e.file_name().to_string_lossy().contains(".sift-tmp-")),
        "temp file leaked"
    );
}

#[test]
fn undo_refuses_occupied_source_and_preserves_both_files() {
    let s = Sandbox::new("occupied");
    let src = write_dated(&s.root, "IMG_20241111_200000.jpg", b"moved-data");
    s.ok(&["scan", &s.root_arg()]);
    s.ok(&["dates", "--apply"]);
    assert!(!src.exists());
    let dst = only_file(&s.out);
    fs::write(&src, b"user-new-file").unwrap();
    let out = s.run(&["undo", "--json"]);
    assert_eq!(out.status.code(), Some(3), "partial report expected");
    let env: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(env["ok"], false);
    assert_eq!(env["errors"][0]["code"], "conflict");
    assert_eq!(env["errors"][0]["stage"], "restore_conflict");
    assert_eq!(fs::read(&src).unwrap(), b"user-new-file");
    assert_eq!(fs::read(&dst).unwrap(), b"moved-data");
}

#[test]
fn offline_root_reports_typed_error_and_scans_other_root() {
    let s = Sandbox::new("offline");
    write_dated(&s.root, "IMG_20241212_210000.jpg", b"online");
    let missing = s.dir.join("missing-root");
    let out = s.run(&["scan", &s.root_arg(), &missing.to_string_lossy(), "--json"]);
    assert_eq!(out.status.code(), Some(3), "partial scan expected");
    let env: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(env["ok"], false);
    assert_eq!(env["errors"][0]["code"], "source_missing");
    assert_eq!(env["errors"][0]["stage"], "offline_root");
    assert_eq!(env["errors"][0]["retryable"], true);
    assert!(
        env["errors"][0]["hint"]
            .as_str()
            .unwrap()
            .contains("reconnect")
    );
    assert_eq!(env["data"]["files_found"], 1);
}

fn catalog_ref(cat: &Catalog, path: &Path) -> FileRef {
    let target = fs::canonicalize(path).unwrap();
    let target = target.to_string_lossy().into_owned();
    let row = cat
        .dedup_rows()
        .unwrap()
        .into_iter()
        .find(|r| r.path == target)
        .unwrap_or_else(|| panic!("missing catalog row for {target}"));
    FileRef {
        path: row.path,
        size: row.size,
        mtime_ns: row.mtime_ns,
        hash: row.hash,
    }
}

fn write_review_plan(
    s: &Sandbox,
    kinds: &[&str],
    specs: &[(&str, &Path, &[&Path])],
) -> (Plan, Vec<String>) {
    let cat = Catalog::open(&s.data.join("catalog.sqlite")).unwrap();
    let mut roots: Vec<String> = cat.roots().unwrap().into_iter().map(|(_, p)| p).collect();
    roots.sort();
    let groups: Vec<Group> = specs
        .iter()
        .map(|(kind, keeper, copies)| Group {
            kind: (*kind).into(),
            hash: "x".into(),
            keeper: catalog_ref(&cat, keeper),
            copies: copies
                .iter()
                .map(|p| catalog_ref(&cat, p))
                .collect::<Vec<_>>(),
            review_only: !sift_media_core::dedup::can_auto_act(kind),
        })
        .collect();
    let ids = groups.iter().map(review::group_id).collect();
    let mut plan = Plan {
        kinds: kinds.iter().map(|k| (*k).to_string()).collect(),
        groups,
        ..Default::default()
    };
    plan.seal(roots);
    drop(cat);
    fs::create_dir_all(s.data.join("manifests")).unwrap();
    fs::write(
        s.data.join("manifests").join("dedup.plan.json"),
        serde_json::to_string_pretty(&plan).unwrap(),
    )
    .unwrap();
    (plan, ids)
}

#[test]
fn review_only_similar_group_clean_and_apply_share_exact_default() {
    let s = Sandbox::new("shared-policy");
    let a1 = write_dated(&s.root, "a1.jpg", b"exact-bytes");
    std::thread::sleep(std::time::Duration::from_millis(10));
    let a2 = write_dated(&s.root, "a2.jpg", b"exact-bytes");
    let s1 = write_dated(&s.root, "s1.jpg", b"similar-one");
    let s2 = write_dated(&s.root, "s2.jpg", b"similar-two");
    s.ok(&["scan", &s.root_arg()]);
    let (_plan, ids) = write_review_plan(
        &s,
        &["exact", "similar"],
        &[("exact", &a1, &[&a2]), ("similar", &s1, &[&s2])],
    );
    s.ok(&["review", "remove", &ids[1]]);

    let dry = s.run(&["clean", "--json"]);
    assert_eq!(
        dry.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&dry.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&dry.stdout).unwrap();
    assert_eq!(
        env["data"]["planned"], 2,
        "unreviewed exact copy + approved similar copy must plan"
    );
    assert!(a1.exists() && a2.exists() && s1.exists() && s2.exists());

    let dates = s.run(&["dates", "--json"]);
    assert_eq!(
        dates.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&dates.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&dates.stdout).unwrap();
    assert_eq!(
        env["data"]["total_files"], 2,
        "dates must skip the two removable copies"
    );
    assert_eq!(env["data"]["skipped_dedup"], 2);

    let applied = s.run(&["dedup", "apply", "--apply", "--json"]);
    assert_eq!(
        applied.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&applied.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&applied.stdout).unwrap();
    assert_eq!(
        env["data"]["placed"], 2,
        "apply must move the same two copies as clean"
    );
    assert!(a1.exists() && s1.exists(), "keepers stay");
    assert!(
        !a2.exists() && !s2.exists(),
        "removable exact + approved similar copies move"
    );
}

#[test]
fn review_keep_exact_blocks_apply_and_clean_and_dates_keeps_it() {
    let s = Sandbox::new("keep-exact");
    let a1 = write_dated(&s.root, "a1.jpg", b"exact-bytes");
    std::thread::sleep(std::time::Duration::from_millis(10));
    let a2 = write_dated(&s.root, "a2.jpg", b"exact-bytes");
    let s1 = write_dated(&s.root, "s1.jpg", b"similar-one");
    let s2 = write_dated(&s.root, "s2.jpg", b"similar-two");
    s.ok(&["scan", &s.root_arg()]);
    let (_plan, ids) = write_review_plan(
        &s,
        &["exact", "similar"],
        &[("exact", &a1, &[&a2]), ("similar", &s1, &[&s2])],
    );
    s.ok(&["review", "keep", &ids[0]]);
    s.ok(&["review", "remove", &ids[1]]);

    let dry = s.run(&["clean", "--json"]);
    assert_eq!(
        dry.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&dry.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&dry.stdout).unwrap();
    assert_eq!(
        env["data"]["planned"], 1,
        "kept exact copy must not be planned"
    );
    let dates = s.run(&["dates", "--json"]);
    assert_eq!(
        dates.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&dates.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&dates.stdout).unwrap();
    assert_eq!(
        env["data"]["total_files"], 3,
        "kept exact copy must remain in date view"
    );

    let applied = s.run(&["dedup", "apply", "--apply", "--json"]);
    assert_eq!(
        applied.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&applied.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&applied.stdout).unwrap();
    assert_eq!(env["data"]["placed"], 1, "kept exact copy must not move");
    assert!(
        a1.exists() && a2.exists() && s1.exists(),
        "keepers and kept exact copy stay"
    );
    assert!(!s2.exists(), "approved similar copy moves");
}

#[test]
fn overlapping_groups_never_remove_another_groups_keeper() {
    let s = Sandbox::new("keeper-protected");
    let k = write_dated(&s.root, "k.jpg", b"keeper-k");
    let x = write_dated(&s.root, "x.jpg", b"shared-keeper");
    let y = write_dated(&s.root, "y.jpg", b"removable-y");
    s.ok(&["scan", &s.root_arg()]);
    let (_plan, ids) = write_review_plan(
        &s,
        &["similar"],
        &[("similar", &k, &[&x]), ("similar", &x, &[&y])],
    );
    s.ok(&["review", "remove", &ids[0], &ids[1]]);

    let dry = s.run(&["clean", "--json"]);
    assert_eq!(
        dry.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&dry.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&dry.stdout).unwrap();
    assert_eq!(
        env["data"]["planned"], 1,
        "only y is removable; x is a keeper in another group"
    );
    let applied = s.run(&["dedup", "apply", "--apply", "--json"]);
    assert_eq!(
        applied.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&applied.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&applied.stdout).unwrap();
    assert_eq!(env["data"]["placed"], 1);
    assert!(
        k.exists() && x.exists(),
        "protected keeper x must never be removed"
    );
    assert!(!y.exists(), "unprotected copy y moves");
}

fn write_decisions_file(s: &Sandbox, value: &serde_json::Value) -> PathBuf {
    let path = s.data.join("manifests").join("review.decisions.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, serde_json::to_string_pretty(value).unwrap()).unwrap();
    path
}

#[test]
fn review_remove_overrides_previous_keep_for_shared_copy_paths() {
    let s = Sandbox::new("keep-remove-shared");
    let k1 = write_dated(&s.root, "k1.jpg", b"keeper-one");
    let k2 = write_dated(&s.root, "k2.jpg", b"keeper-two");
    let shared = write_dated(&s.root, "shared.jpg", b"shared-copy");
    s.ok(&["scan", &s.root_arg()]);
    let (_plan, ids) = write_review_plan(
        &s,
        &["similar"],
        &[("similar", &k1, &[&shared]), ("similar", &k2, &[&shared])],
    );
    s.ok(&["review", "keep", &ids[0]]);
    let after_keep = s.ok(&["review", "list", "--json"]);
    let env: serde_json::Value = serde_json::from_slice(&after_keep.stdout).unwrap();
    assert!(
        env["data"]
            .as_array()
            .unwrap()
            .iter()
            .all(|g| g["states"][0]["state"] == "keep")
    );

    s.ok(&["review", "remove", &ids[0]]);
    let listed = s.run(&["review", "list", "--json"]);
    assert_eq!(
        listed.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&listed.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&listed.stdout).unwrap();
    assert!(
        env["data"]
            .as_array()
            .unwrap()
            .iter()
            .all(|g| g["states"][0]["state"] == "remove"),
        "latest keep/remove must apply to every occurrence: {env}"
    );
    let clean = s.run(&["clean", "--json"]);
    assert_eq!(
        clean.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&clean.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&clean.stdout).unwrap();
    assert_eq!(
        env["data"]["planned"], 1,
        "shared copy must be removable again"
    );
}

#[test]
fn stale_decisions_do_not_block_review_recovery() {
    let s = Sandbox::new("stale-recovery");
    let a = write_dated(&s.root, "a.jpg", b"keeper-a");
    let b = write_dated(&s.root, "b.jpg", b"copy-b");
    s.ok(&["scan", &s.root_arg()]);
    let (plan, ids) = write_review_plan(&s, &["similar"], &[("similar", &a, &[&b])]);
    let old_bytes = {
        let old = serde_json::json!({
            "version": 3,
            "plan_digest": plan.digest,
            "groups": [{
                "id": ids[0],
                "kind": "similar",
                "keeper": plan.groups[0].keeper.path,
                "copies": [plan.groups[0].copies[0].path],
                "decision": "",
                "remove": [plan.groups[0].copies[0].path]
            }]
        });
        let path = write_decisions_file(&s, &old);
        fs::read_to_string(&path).unwrap()
    };

    // Mutations still refuse stale/old decisions with recovery guidance.
    let clean = s.run(&["clean", "--json"]);
    assert_eq!(clean.status.code(), Some(4));
    let env: serde_json::Value = serde_json::from_slice(&clean.stdout).unwrap();
    let msg = env["errors"][0]["error"].as_str().unwrap();
    assert!(msg.contains("sift review keep"), "{msg}");
    assert!(msg.contains("back up"), "{msg}");

    // review list warns and shows undecided without touching the file.
    let listed = s.run(&["review", "list", "--json"]);
    assert_eq!(
        listed.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&listed.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&listed.stdout).unwrap();
    assert!(!env["warnings"].as_array().unwrap().is_empty(), "{env}");
    assert_eq!(env["data"][0]["states"][0]["state"], "undecided");
    assert_eq!(
        fs::read_to_string(s.data.join("manifests/review.decisions.json")).unwrap(),
        old_bytes
    );

    // review keep backs up the old file, warns, and starts fresh.
    let kept = s.run(&["review", "keep", &ids[0], "--json"]);
    assert_eq!(
        kept.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&kept.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&kept.stdout).unwrap();
    assert!(!env["warnings"].as_array().unwrap().is_empty(), "{env}");
    let manifests = s.data.join("manifests");
    let backup = fs::read_dir(&manifests)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("review.decisions.json.bak."))
        })
        .expect("backup file created");
    assert_eq!(fs::read_to_string(&backup).unwrap(), old_bytes);
    let fresh: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(manifests.join("review.decisions.json")).unwrap())
            .unwrap();
    assert_eq!(fresh["version"], 4);
    assert_eq!(fresh["groups"][0]["states"][0]["state"], "keep");
}

#[test]
fn stale_v4_digest_also_recovers_via_review_update() {
    let s = Sandbox::new("stale-v4");
    let a = write_dated(&s.root, "a.jpg", b"keeper-a");
    let b = write_dated(&s.root, "b.jpg", b"copy-b");
    s.ok(&["scan", &s.root_arg()]);
    let (_plan, ids) = write_review_plan(&s, &["similar"], &[("similar", &a, &[&b])]);
    let stale = serde_json::json!({
        "version": 4,
        "plan_digest": "stale-digest",
        "groups": []
    });
    write_decisions_file(&s, &stale);
    let listed = s.run(&["review", "list", "--json"]);
    assert_eq!(
        listed.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&listed.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&listed.stdout).unwrap();
    assert!(!env["warnings"].as_array().unwrap().is_empty());
    assert_eq!(env["data"][0]["states"][0]["state"], "undecided");
    let removed = s.run(&["review", "remove", &ids[0], "--json"]);
    assert_eq!(
        removed.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&removed.stderr)
    );
    let clean = s.run(&["clean", "--json"]);
    assert_eq!(
        clean.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&clean.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&clean.stdout).unwrap();
    assert_eq!(env["data"]["planned"], 1);
}

#[test]
fn rescan_prunes_deleted_file_and_keeps_journal_history() {
    let s = Sandbox::new("prune");
    let dated = write_dated(&s.root, "IMG_20240101_011233.jpg", b"dated");
    s.ok(&["scan", &s.root_arg()]);
    s.ok(&["dates", "--apply"]);
    assert!(!dated.exists());
    let extra = write_dated(&s.root, "extra.jpg", b"extra");
    s.ok(&["scan", &s.root_arg()]);
    let extra_canon = fs::canonicalize(&extra).unwrap();
    fs::remove_file(&extra).unwrap();

    let out = s.run(&["scan", &s.root_arg(), "--json"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(env["data"]["pruned"], 1);
    assert_eq!(env["data"]["files_found"], 0);

    let cat = Catalog::open(&s.data.join("catalog.sqlite")).unwrap();
    assert_eq!(cat.file_hash(&extra_canon.to_string_lossy()).unwrap(), None);
    assert!(
        !cat.journal_entries().unwrap().is_empty(),
        "journal history preserved"
    );
    drop(cat);

    let audit = s.ok(&["audit", "--format", "csv", "--json"]);
    let env: serde_json::Value = serde_json::from_slice(&audit.stdout).unwrap();
    assert!(env["data"]["actions"].as_u64().unwrap() >= 1);
}

#[test]
fn offline_root_rows_are_not_pruned_while_healthy_root_prunes() {
    let s = Sandbox::new("prune-offline");
    let root_a = s.root.clone();
    let root_b = s.dir.join("root-b");
    fs::create_dir_all(&root_b).unwrap();
    let a_file = root_a.join("a.jpg");
    let b_file = root_b.join("b.jpg");
    fs::write(&a_file, b"a-data").unwrap();
    fs::write(&b_file, b"b-data").unwrap();
    let a_canon = fs::canonicalize(&a_file).unwrap();
    let b_canon = fs::canonicalize(&b_file).unwrap();
    s.ok(&["scan", &s.root_arg(), &root_b.to_string_lossy()]);
    fs::rename(&root_b, s.dir.join("root-b-offline")).unwrap();
    fs::remove_file(&a_file).unwrap();

    let out = s.run(&["scan", &s.root_arg(), &root_b.to_string_lossy(), "--json"]);
    assert_eq!(out.status.code(), Some(3));
    let env: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(env["data"]["pruned"], 1);
    assert!(
        env["errors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["stage"] == "offline_root")
    );

    let cat = Catalog::open(&s.data.join("catalog.sqlite")).unwrap();
    assert_eq!(cat.file_hash(&a_canon.to_string_lossy()).unwrap(), None);
    assert!(cat.file_hash(&b_canon.to_string_lossy()).unwrap().is_some());
}

#[cfg(unix)]
#[test]
fn unreadable_folder_prevents_prune() {
    use std::os::unix::fs::PermissionsExt;
    let s = Sandbox::new("prune-perm");
    let sub = s.root.join("sub");
    fs::create_dir_all(&sub).unwrap();
    let stale = sub.join("stale.jpg");
    fs::write(&stale, b"stale-data").unwrap();
    s.ok(&["scan", &s.root_arg()]);
    let stale_canon = fs::canonicalize(&stale).unwrap();
    fs::remove_file(&stale).unwrap();
    let old = fs::metadata(&sub).unwrap().permissions();
    fs::set_permissions(&sub, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read_dir(&sub).is_ok() {
        fs::set_permissions(&sub, old).unwrap();
        return; // running with privileges that bypass mode bits
    }
    let out = s.run(&["scan", &s.root_arg(), "--json"]);
    assert_eq!(
        out.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    fs::set_permissions(&sub, old).unwrap();
    let cat = Catalog::open(&s.data.join("catalog.sqlite")).unwrap();
    assert!(
        cat.file_hash(&stale_canon.to_string_lossy())
            .unwrap()
            .is_some(),
        "unreadable folder must not prune old row"
    );
}

#[test]
fn dedup_apply_is_dry_run_without_apply_flag() {
    let s = Sandbox::new("apply-dryrun");
    let a = write_dated(&s.root, "a.jpg", b"same");
    std::thread::sleep(std::time::Duration::from_millis(10));
    let b = write_dated(&s.root, "b.jpg", b"same");
    s.ok(&["scan", &s.root_arg()]);
    s.ok(&["dedup", "plan", "--kinds", "exact"]);

    let dry = s.run(&["dedup", "apply", "--json"]);
    assert_eq!(
        dry.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&dry.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&dry.stdout).unwrap();
    assert_eq!(env["data"]["applied"], false);
    assert_eq!(env["data"]["placed"], 0);
    assert_eq!(env["data"]["copies"], 1);
    assert_eq!(env["data"]["items"][0]["action"], "planned");
    assert!(a.exists() && b.exists(), "dry-run must not move files");
    assert!(files(&s.out.join("Duplicates/Staged")).is_empty());

    let applied = s.run(&["dedup", "apply", "--apply", "--json"]);
    assert_eq!(
        applied.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&applied.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&applied.stdout).unwrap();
    assert_eq!(env["data"]["applied"], true);
    assert_eq!(env["data"]["placed"], 1);
    assert!(a.exists());
    assert!(!b.exists());
    assert_eq!(files(&s.out.join("Duplicates/Staged")).len(), 1);
}

#[test]
fn undo_op_targets_one_operation_and_dry_run_previews() {
    let s = Sandbox::new("undo-op");
    let f1 = write_dated(&s.root, "IMG_20240101_011233.jpg", b"first");
    s.ok(&["scan", &s.root_arg()]);
    s.ok(&["dates", "--apply"]);
    let f2 = write_dated(&s.root, "IMG_20240202_101010.jpg", b"second");
    s.ok(&["scan", &s.root_arg()]);
    s.ok(&["dates", "--apply"]);
    assert!(!f1.exists() && !f2.exists());

    let journal_path = s.data.join("manifests/journal.jsonl");
    let before = fs::read_to_string(&journal_path).unwrap();
    let op_for = |name: &str| -> String {
        before
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .filter(|v| {
                v["op"]
                    .as_str()
                    .is_some_and(|op| op.starts_with("move:dates:"))
                    && v["status"] == "ok"
            })
            .find(|v| {
                ["src", "dst"]
                    .iter()
                    .any(|field| v[*field].as_str().is_some_and(|path| path.ends_with(name)))
            })
            .and_then(|v| v["op_id"].as_str().map(str::to_string))
            .unwrap_or_else(|| panic!("missing journal op for {name}"))
    };
    let op1 = op_for("IMG_20240101_011233.jpg");
    let op2 = op_for("IMG_20240202_101010.jpg");
    assert_ne!(op1, op2, "expected two date-sort op ids");

    let dry = s.run(&["undo", "--op", &op1, "--dry-run", "--json"]);
    assert_eq!(
        dry.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&dry.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&dry.stdout).unwrap();
    assert_eq!(env["data"]["applied"], false);
    assert_eq!(env["data"]["planned_restore"], 1);
    assert_eq!(env["data"]["restored"], 0);
    assert!(!f1.exists() && !f2.exists(), "dry-run must not move files");
    assert_eq!(fs::read_to_string(&journal_path).unwrap(), before);

    let one = s.run(&["undo", "--op", &op1, "--json"]);
    assert_eq!(
        one.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&one.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&one.stdout).unwrap();
    assert_eq!(env["data"]["applied"], true);
    assert_eq!(env["data"]["restored"], 1);
    assert!(f1.exists(), "selected operation is restored");
    assert!(!f2.exists(), "other operation untouched");

    let bad = s.run(&["undo", "--op", "missing-op", "--json"]);
    assert!(!bad.status.success());
    let env: serde_json::Value = serde_json::from_slice(&bad.stdout).unwrap();
    assert_eq!(env["errors"][0]["code"], "not_found");
    assert!(
        env["errors"][0]["error"]
            .as_str()
            .unwrap()
            .contains("sift audit")
    );

    let dry_all = s.run(&["undo", "--dry-run", "--json"]);
    assert_eq!(
        dry_all.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&dry_all.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&dry_all.stdout).unwrap();
    assert_eq!(env["data"]["applied"], false);
    assert_eq!(
        env["data"]["planned_restore"], 1,
        "only op2 remains undoable"
    );
    let all = s.run(&["undo", "--op", &op2, "--json"]);
    assert_eq!(
        all.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&all.stderr)
    );
    assert!(f1.exists() && f2.exists());
}

#[test]
fn review_list_shows_copy_resolution_and_match_distance() {
    let s = Sandbox::new("review-metrics");
    let a = write_dated(&s.root, "keeper.jpg", b"keeper-data");
    let b = write_dated(&s.root, "copy.jpg", b"copy-data");
    s.ok(&["scan", &s.root_arg()]);
    let (plan, _ids) = write_review_plan(&s, &["similar"], &[("similar", &a, &[&b])]);
    let keeper_hash = plan.groups[0].keeper.hash.clone();
    let copy_hash = plan.groups[0].copies[0].hash.clone();
    let mut cat = Catalog::open(&s.data.join("catalog.sqlite")).unwrap();
    let keeper_sig = Signature {
        dhash: 0xaaaa_aaaa_aaaa_aaaa,
        width: 1600,
        height: 1200,
        luma: vec![100u8; 64 * 64],
    };
    let copy_sig = Signature {
        dhash: 0xaaaa_aaaa_aaaa_aaa5,
        width: 800,
        height: 600,
        luma: vec![102u8; 64 * 64],
    };
    cat.put_signatures(&[
        (keeper_hash.as_str(), &keeper_sig),
        (copy_hash.as_str(), &copy_sig),
    ])
    .unwrap();
    drop(cat);

    let listed = s.run(&["review", "list", "--json"]);
    assert_eq!(
        listed.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&listed.stderr)
    );
    let env: serde_json::Value = serde_json::from_slice(&listed.stdout).unwrap();
    assert_eq!(env["data"][0]["keeper_resolution"], "1600x1200", "{env}");
    let copy = &env["data"][0]["copies"][0];
    assert_eq!(copy["resolution"], "800x600", "{env}");
    assert_eq!(copy["match_distance"]["kind"], "similar", "{env}");
    assert!(
        copy["match_distance"]["dhash_bits"].as_u64().unwrap() > 0,
        "{env}"
    );
    let mad = copy["match_distance"]["luma_mad"].as_f64().unwrap();
    assert!((mad - 2.0).abs() < 0.001, "{mad}");

    let human = s.run(&["review", "list"]);
    assert_eq!(
        human.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&human.stderr)
    );
    let text = String::from_utf8_lossy(&human.stdout);
    assert!(text.contains("1600x1200"), "{text}");
    assert!(text.contains("resolution 800x600"), "{text}");
    assert!(text.contains("distance similar"), "{text}");
}
