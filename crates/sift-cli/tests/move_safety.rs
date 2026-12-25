use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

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
    let dst = only_file(&s.out.join("2024-01"));
    assert_eq!(fs::read(&dst).unwrap(), b"first");

    fs::write(&src, b"second").unwrap();
    s.ok(&["scan", &s.root_arg()]);
    let _ = s.run(&["dates", "--apply"]);
    assert_eq!(fs::read(&dst).unwrap(), b"first", "destination overwritten");
    assert_eq!(
        fs::read(&src).unwrap(),
        b"second",
        "source lost on collision"
    );
    assert_eq!(files(&s.out).len(), 1);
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
    run(&["scan", &s.root_arg()]);
    run(&["dates", "--apply"]);
    assert!(!src.exists(), "source should move into out");
    assert_eq!(files(&out).len(), 1);
    run(&["scan", &s.root_arg()]);
    run(&["dates", "--apply"]);
    assert_eq!(
        files(&out).len(),
        1,
        "output tree was rescanned or duplicated"
    );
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
fn dedup_dup_moves_to_staging_and_undo_restores() {
    let s = Sandbox::new("staging");
    let a = write_dated(&s.root, "a.jpg", b"same");
    std::thread::sleep(std::time::Duration::from_millis(10));
    let b = write_dated(&s.root, "b.jpg", b"same");
    s.ok(&["scan", &s.root_arg()]);
    s.ok(&["dedup", "plan", "--kinds", "exact"]);
    s.ok(&["dedup", "apply", "--json"]);
    assert!(a.exists(), "keeper must stay");
    assert!(!b.exists(), "duplicate should move to staging");
    let staged = files(&s.out.join("_staging"));
    assert_eq!(staged.len(), 1);
    assert_eq!(fs::read(&staged[0]).unwrap(), b"same");
    s.ok(&["undo"]);
    assert!(a.exists());
    assert_eq!(fs::read(&b).unwrap(), b"same");
    assert!(files(&s.out.join("_staging")).is_empty());
}

#[test]
fn review_approved_copy_is_skipped_by_dates_and_staged_by_dedup() {
    let s = Sandbox::new("review");
    let a_path = write_dated(&s.root, "IMG_20240808_170000.jpg", b"keeper-data");
    let b_path = write_dated(&s.root, "IMG_20240809_170000.jpg", b"copy-data");
    s.ok(&["scan", &s.root_arg()]);
    fs::create_dir_all(s.data.join("manifests")).unwrap();
    // canonicalize to match scan catalog paths on macOS / Windows temp dirs.
    let a = fs::canonicalize(&a_path).unwrap();
    let b = fs::canonicalize(&b_path).unwrap();
    // Compute review group id with the same formula as review::group_id.
    let mut h = blake3::Hasher::new();
    h.update(b"similar\n");
    h.update(a.to_string_lossy().as_bytes());
    h.update(b"\n");
    h.update(b.to_string_lossy().as_bytes());
    h.update(b"\n");
    let id = format!("g-{}", &h.finalize().to_hex()[..12]);
    let plan = serde_json::json!({
        "groups": [{
            "kind": "similar",
            "hash": "x",
            "keeper": {"path": a.to_string_lossy(), "size": 11, "mtime_ns": 0},
            "copies": [{"path": b.to_string_lossy(), "size": 9, "mtime_ns": 0}],
            "review_only": true
        }],
        "files_in_groups": 2,
        "copies": 1,
        "bytes_reclaimable": 0,
        "errors": []
    });
    fs::write(
        s.data.join("manifests").join("dedup.plan.json"),
        serde_json::to_string(&plan).unwrap(),
    )
    .unwrap();
    let decisions = serde_json::json!({
        "version": 1,
        "groups": [{
            "id": id,
            "kind": "similar",
            "keeper": a.to_string_lossy(),
            "copies": [b.to_string_lossy()],
            "decision": "approve"
        }]
    });
    fs::write(
        s.data.join("manifests").join("review.decisions.json"),
        serde_json::to_string(&decisions).unwrap(),
    )
    .unwrap();

    s.ok(&["dates", "--apply"]);
    assert!(!a.exists(), "keeper should move to dates");
    assert!(b.exists(), "approved duplicate should be skipped by dates");
    assert_eq!(files(&s.out).len(), 1);
    s.ok(&["undo"]);
    assert!(a.exists());

    s.ok(&["dedup", "apply"]);
    assert!(a.exists());
    assert!(!b.exists(), "approved duplicate should move to staging");
    let staged = files(&s.out.join("_staging"));
    assert_eq!(staged.len(), 1);
    assert_eq!(fs::read(&staged[0]).unwrap(), b"copy-data");
    s.ok(&["undo"]);
    assert_eq!(fs::read(&b).unwrap(), b"copy-data");
}
