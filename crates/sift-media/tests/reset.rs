use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

static SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "sift-reset-{tag}-{}-{nanos}-{seq}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut map = BTreeMap::new();
    for entry in WalkDir::new(root).into_iter().filter_map(Result::ok) {
        if entry.file_type().is_file() {
            let rel = entry
                .path()
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            map.insert(rel, fs::read(entry.path()).unwrap());
        }
    }
    map
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sift"))
        .args(["--json"])
        .args(args)
        .output()
        .unwrap()
}

fn parse(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap()
}

fn write_legacy_031(root: &Path) {
    fs::create_dir_all(root.join("Pictures")).unwrap();
    fs::write(root.join("Pictures/IMG_20261209_101500.jpg"), b"media").unwrap();
    fs::create_dir_all(root.join("Sift/Dates/2026-12/week-2")).unwrap();
    fs::write(
        root.join("Sift/Dates/2026-12/week-2/old.jpg"),
        b"old-sorted-media",
    )
    .unwrap();
    fs::create_dir_all(root.join("old-state/manifests")).unwrap();
    fs::write(root.join("old-state/catalog.sqlite"), b"sqlite-old").unwrap();
    fs::write(
        root.join("old-state/manifests/dates.plan.json"),
        b"{\"schema_version\":1,\"digest\":\"legacy\"}",
    )
    .unwrap();
    fs::write(
        root.join("old-state/manifests/journal.jsonl"),
        b"{\"old\":true}\n",
    )
    .unwrap();
}

#[test]
fn old_031_state_and_unowned_sift_stay_untouched_on_failed_reset() {
    let dir = temp_dir("old031");
    let root = dir.join("library");
    write_legacy_031(&root);
    let before = snapshot(&dir);

    // The old Sift tree has no 1.0 marker, so init refuses without adopting it.
    let out = run(&["library", "init", root.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(4));
    let value = parse(&out);
    assert_eq!(value["errors"][0]["code"], "conflict");
    assert_eq!(snapshot(&dir), before);

    // Removed workspace flags fail before any filesystem access.
    let old_state = root.join("old-state");
    let out = run(&[
        "--state-dir",
        old_state.to_str().unwrap(),
        "--out",
        dir.join("out").to_str().unwrap(),
        "status",
    ]);
    assert_eq!(out.status.code(), Some(2));
    let value = parse(&out);
    assert_eq!(value["errors"][0]["code"], "invalid_input");
    assert_eq!(snapshot(&dir), before);
    assert!(!dir.join("out").exists());
}

#[test]
fn removed_state_and_output_environment_variables_fail_closed() {
    let dir = temp_dir("env");
    let old_state = dir.join("old-state");
    fs::create_dir_all(&old_state).unwrap();
    fs::write(old_state.join("catalog.sqlite"), b"old").unwrap();
    let before = snapshot(&dir);
    for var in ["SIFT_STATE_DIR", "SIFT_DATA_DIR", "SIFT_OUT"] {
        let out = Command::new(env!("CARGO_BIN_EXE_sift"))
            .env(var, &old_state)
            .args([
                "--json",
                "--library",
                dir.to_str().unwrap(),
                "library",
                "info",
            ])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
        let value = parse(&out);
        assert_eq!(value["errors"][0]["code"], "invalid_input");
        assert_eq!(snapshot(&dir), before);
    }
}

#[test]
fn legacy_plan_is_rejected_and_untouched() {
    let dir = temp_dir("legacy-plan");
    let root = dir.join("library");
    fs::create_dir_all(root.join("Pictures")).unwrap();
    fs::write(root.join("Pictures/IMG_20261209_101500.jpg"), b"media").unwrap();
    fs::write(
        root.join("dates.plan.json"),
        b"{\"schema_version\":1,\"digest\":\"old\"}",
    )
    .unwrap();
    let before = fs::read(root.join("dates.plan.json")).unwrap();
    let out = run(&["library", "init", root.to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );

    let out = run(&[
        "--library",
        root.to_str().unwrap(),
        "dates",
        "--plan",
        root.join("dates.plan.json").to_str().unwrap(),
        "--apply",
    ]);
    assert_eq!(out.status.code(), Some(2));
    let value = parse(&out);
    assert_eq!(value["errors"][0]["code"], "invalid_input");
    assert_eq!(fs::read(root.join("dates.plan.json")).unwrap(), before);
    assert!(root.join("Pictures/IMG_20261209_101500.jpg").is_file());
}

#[test]
fn fresh_cli_reset_leaves_old_state_and_legacy_plan_untouched() {
    let dir = temp_dir("fresh-reset");
    let root = dir.join("library");
    let old_state = dir.join("old-state");
    fs::create_dir_all(root.join("Pictures")).unwrap();
    let media = root.join("Pictures/IMG_20261209_101500.jpg");
    fs::write(&media, b"phone-photo").unwrap();
    fs::create_dir_all(old_state.join("manifests")).unwrap();
    fs::write(old_state.join("catalog.sqlite"), b"old-catalog").unwrap();
    fs::write(
        old_state.join("manifests/dates.plan.json"),
        b"{\"schema_version\":1,\"digest\":\"legacy\"}",
    )
    .unwrap();
    let legacy_plan = root.join("dates.plan.json");
    fs::write(
        &legacy_plan,
        b"{\"schema_version\":1,\"digest\":\"legacy\"}",
    )
    .unwrap();
    let old_before = snapshot(&old_state);
    let legacy_before = fs::read(&legacy_plan).unwrap();

    let out = run(&["library", "init", root.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    let out = run(&[
        "--library",
        root.to_str().unwrap(),
        "plan",
        "create",
        "--mode",
        "date",
    ]);
    assert_eq!(out.status.code(), Some(0));
    let plan_id = parse(&out)["data"]["plan_id"].as_str().unwrap().to_string();
    let out = run(&[
        "--library",
        root.to_str().unwrap(),
        "plan",
        "apply",
        &plan_id,
    ]);
    assert_eq!(out.status.code(), Some(0));
    assert!(
        root.join("Sift/Dates/2026-12/week-2/IMG_20261209_101500.jpg")
            .is_file()
    );
    assert_eq!(snapshot(&old_state), old_before);
    assert_eq!(fs::read(&legacy_plan).unwrap(), legacy_before);
}

#[test]
fn photo_sorter_run_records_are_not_imported_and_media_scans_normally() {
    let dir = temp_dir("sorter");
    let root = dir.join("library");
    fs::create_dir_all(root.join("2026/12-December")).unwrap();
    let media = root.join("2026/12-December/IMG_20261209_101500.jpg");
    fs::write(&media, b"phone-photo").unwrap();
    let run_record = root.join(".PhotoSorter/runs/run-1.json");
    fs::create_dir_all(run_record.parent().unwrap()).unwrap();
    fs::write(&run_record, b"{\"run_id\":\"run-1\",\"undo\":[]}").unwrap();
    let run_before = fs::read(&run_record).unwrap();

    let out = run(&["library", "init", root.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    let out = run(&[
        "--library",
        root.to_str().unwrap(),
        "plan",
        "create",
        "--mode",
        "date",
    ]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let value = parse(&out);
    assert_eq!(value["data"]["actions"]["move"], 1);
    let plan_id = value["data"]["plan_id"].as_str().unwrap();
    let plan_path = root
        .join("Sift/.sift/plans")
        .join(format!("{plan_id}.json"));
    let plan_text = fs::read_to_string(&plan_path).unwrap();
    assert!(!plan_text.contains(".PhotoSorter"));
    assert!(!plan_text.contains("run-1.json"));

    let out = run(&[
        "--library",
        root.to_str().unwrap(),
        "plan",
        "apply",
        plan_id,
    ]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(
        root.join("Sift/Dates/2026-12/week-2/IMG_20261209_101500.jpg")
            .is_file()
    );
    assert_eq!(fs::read(&run_record).unwrap(), run_before);
}
