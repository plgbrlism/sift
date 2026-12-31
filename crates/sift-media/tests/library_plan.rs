use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct Sandbox {
    dir: PathBuf,
    root: PathBuf,
}

impl Sandbox {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "sift-r-core-{tag}-{}-{nanos}-{seq}",
            std::process::id()
        ));
        let root = dir.join("library");
        fs::create_dir_all(root.join("Pictures")).unwrap();
        Self { dir, root }
    }

    fn cmd(&self, extra: &[&str], with_library: bool) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_sift"));
        c.arg("--json")
            .arg("--cache-dir")
            .arg(self.dir.join("surface-cache"));
        if with_library {
            c.arg("--library").arg(&self.root);
        }
        c.args(extra);
        c
    }

    fn run(&self, extra: &[&str]) -> Output {
        self.cmd(extra, true).output().unwrap()
    }

    fn init(&self) {
        let out = self
            .cmd(&["library", "init", self.root.to_str().unwrap()], false)
            .output()
            .unwrap();
        assert_json_ok(&out);
    }

    fn json(&self, extra: &[&str]) -> Value {
        let out = self.run(extra);
        assert_json_ok(&out)
    }

    fn plan_create(&self) -> (String, Value) {
        let value = self.json(&["plan", "create", "--mode", "date"]);
        let id = value["plan_id"].as_str().unwrap().to_string();
        (id, value)
    }

    fn plan_file(&self, id: &str) -> PathBuf {
        self.root
            .join("Sift/.sift/plans")
            .join(format!("{id}.json"))
    }

    fn source(&self, name: &str, bytes: &[u8]) {
        fs::write(self.root.join("Pictures").join(name), bytes).unwrap();
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn parse_one_json(bytes: &[u8]) -> Value {
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    let mut de = serde_json::Deserializer::from_str(&text);
    let value = Value::deserialize(&mut de).unwrap();
    de.end().unwrap();
    value
}

use serde::Deserialize;

fn assert_json_ok(out: &Output) -> Value {
    let value = parse_one_json(&out.stdout);
    assert!(
        out.status.success(),
        "exit {:?}: {}",
        out.status.code(),
        value
    );
    assert_eq!(value["ok"], true);
    value["data"].clone()
}

fn assert_json_error(out: &Output, code: &str, exit: i32) -> Value {
    let value = parse_one_json(&out.stdout);
    assert_eq!(value["ok"], false, "{value}");
    assert_eq!(value["errors"][0]["code"], code, "{value}");
    assert_eq!(out.status.code(), Some(exit), "{value}");
    value
}

#[test]
fn init_creates_only_state_and_plan_create_does_not_move_or_bump_revision() {
    let s = Sandbox::new("init");
    s.source("IMG_20261209_101500.jpg", b"one");
    s.source("IMG_20261210_101500.jpg", b"two");
    s.init();
    assert!(s.root.join("Sift/.sift/library.json").is_file());
    assert!(s.root.join("Pictures/IMG_20261209_101500.jpg").is_file());
    assert!(!s.root.join("Sift/Dates").exists());
    assert_eq!(
        fs::read_to_string(s.root.join("Sift/.sift/revision"))
            .unwrap()
            .trim(),
        "0"
    );

    let (id, summary) = s.plan_create();
    assert_eq!(summary["actions"]["move"], 2);
    assert!(s.plan_file(&id).is_file());
    assert!(s.root.join("Pictures/IMG_20261209_101500.jpg").is_file());
    assert_eq!(
        fs::read_to_string(s.root.join("Sift/.sift/revision"))
            .unwrap()
            .trim(),
        "0"
    );
}

#[test]
fn plan_edit_excludes_item_and_apply_uses_stored_actions_once() {
    let s = Sandbox::new("apply");
    s.source("IMG_20261209_101500.jpg", b"one");
    s.source("IMG_20261210_101500.jpg", b"two");
    s.init();
    let (id, _) = s.plan_create();
    let plan: Value = serde_json::from_slice(&fs::read(s.plan_file(&id)).unwrap()).unwrap();
    let items = plan["items"].as_array().unwrap();
    let first_id = items[0]["item_id"].as_str().unwrap();
    let edited = s.json(&["plan", "edit", &id, "--exclude", first_id]);
    assert_eq!(edited["actions"]["exclude"], 1);
    assert_eq!(edited["actions"]["move"], 1);
    let digest = edited["digest"].as_str().unwrap().to_string();
    assert_ne!(digest, plan["digest"].as_str().unwrap());

    let report = s.json(&["plan", "apply", &id]);
    assert_eq!(report["moved"], 1);
    assert_eq!(report["state"], "applied");
    assert!(
        s.root
            .join("Sift/Dates/2026-12/week-2/IMG_20261210_101500.jpg")
            .is_file()
    );
    assert!(s.root.join("Pictures/IMG_20261209_101500.jpg").is_file());
    assert_eq!(
        fs::read_to_string(s.root.join("Sift/.sift/revision"))
            .unwrap()
            .trim(),
        "1"
    );

    let second = s.run(&["plan", "apply", &id]);
    assert_json_error(&second, "conflict", 4);
    assert!(
        s.root
            .join("Sift/Dates/2026-12/week-2/IMG_20261210_101500.jpg")
            .is_file()
    );
}

#[test]
fn edited_group_destination_is_applied_from_the_stored_plan() {
    let s = Sandbox::new("edited-dest");
    s.source("IMG_20261209_101500.jpg", b"one");
    s.init();
    let (id, _) = s.plan_create();
    let plan: Value = serde_json::from_slice(&fs::read(s.plan_file(&id)).unwrap()).unwrap();
    let gid = plan["groups"][0]["group_id"].as_str().unwrap();
    let edited = s.json(&["plan", "edit", &id, "--rename-group", gid, "Holiday"]);
    assert_eq!(edited["actions"]["move"], 1);
    assert_eq!(edited["groups"], 1);
    let report = s.json(&["plan", "apply", &id]);
    assert_eq!(report["moved"], 1);
    assert!(
        s.root
            .join("Sift/Dates/2026-12/Holiday/IMG_20261209_101500.jpg")
            .is_file()
    );
    assert!(
        !s.root
            .join("Sift/Dates/2026-12/week-2/IMG_20261209_101500.jpg")
            .exists()
    );
}

#[test]
fn exclude_then_include_reseals_without_moving_and_apply_uses_restored_action() {
    let s = Sandbox::new("include");
    s.source("IMG_20261209_101500.jpg", b"one");
    s.init();
    let (id, _) = s.plan_create();
    let plan: Value = serde_json::from_slice(&fs::read(s.plan_file(&id)).unwrap()).unwrap();
    let item = plan["items"][0]["item_id"].as_str().unwrap();
    let excluded = s.json(&["plan", "edit", &id, "--exclude", item]);
    assert_eq!(excluded["actions"]["exclude"], 1);
    assert!(s.root.join("Pictures/IMG_20261209_101500.jpg").is_file());
    let included = s.json(&["plan", "edit", &id, "--include", item]);
    assert_eq!(included["actions"]["move"], 1);
    assert_ne!(excluded["digest"], included["digest"]);
    let report = s.json(&["plan", "apply", &id]);
    assert_eq!(report["moved"], 1);
    assert!(
        s.root
            .join("Sift/Dates/2026-12/week-2/IMG_20261209_101500.jpg")
            .is_file()
    );
}

#[test]
fn managed_dates_media_is_rebucketed_from_the_stored_plan() {
    let s = Sandbox::new("rebucket");
    s.source("IMG_20261209_101500.jpg", b"one");
    s.init();
    let (week_id, _) = s.plan_create();
    s.json(&["plan", "apply", &week_id]);
    assert!(
        s.root
            .join("Sift/Dates/2026-12/week-2/IMG_20261209_101500.jpg")
            .is_file()
    );

    let month = s.json(&["plan", "create", "--mode", "date", "--granularity", "month"]);
    assert_eq!(month["actions"]["move"], 1);
    let month_id = month["plan_id"].as_str().unwrap();
    let report = s.json(&["plan", "apply", month_id]);
    assert_eq!(report["moved"], 1);
    assert!(
        s.root
            .join("Sift/Dates/2026-12/IMG_20261209_101500.jpg")
            .is_file()
    );
    assert!(
        !s.root
            .join("Sift/Dates/2026-12/week-2/IMG_20261209_101500.jpg")
            .exists()
    );
}

#[test]
fn scan_changes_revision_only_when_catalog_content_changes() {
    let s = Sandbox::new("scan");
    s.source("IMG_20251209_101500.jpg", b"one");
    s.init();
    let first = s.json(&["scan"]);
    assert_eq!(first["revision"], 1);
    assert_eq!(first["revision_changed"], true);
    assert_eq!(first["added"], 1);
    assert!(!s.root.join("Sift/.sift/catalog.sqlite").exists());
    let library_id = s.json(&["library", "info"])["library"]["library_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        s.dir
            .join("surface-cache")
            .join(library_id)
            .join("catalog.sqlite")
            .is_file()
    );
    let second = s.json(&["scan"]);
    assert_eq!(second["revision"], 1);
    assert_eq!(second["revision_changed"], false);

    s.source("IMG_20251210_101500.jpg", b"two");
    let added = s.json(&["scan"]);
    assert_eq!(added["revision"], 2);
    assert_eq!(added["added"], 1);

    s.source("IMG_20251209_101500.jpg", b"changed");
    let changed = s.json(&["scan"]);
    assert_eq!(changed["revision"], 3);
    assert_eq!(changed["changed"], 1);

    fs::remove_file(s.root.join("Pictures/IMG_20251210_101500.jpg")).unwrap();
    let removed = s.json(&["scan"]);
    assert_eq!(removed["revision"], 4);
    assert_eq!(removed["removed"], 1);

    let _ = s.plan_create();
    assert_eq!(
        fs::read_to_string(s.root.join("Sift/.sift/revision"))
            .unwrap()
            .trim(),
        "4"
    );
}

#[test]
fn busy_days_plan_uses_thresholds_names_and_existing_day_folders() {
    let s = Sandbox::new("busy");
    // 2 files on this date stay in the month folder.
    s.source("IMG_20251210_101501.jpg", b"1");
    s.source("IMG_20251210_101502.jpg", b"2");
    // 3 files create a day folder.
    for i in 1..=3 {
        s.source(
            &format!("IMG_20251209_10150{i}.jpg"),
            format!("{i}").as_bytes(),
        );
    }
    // 11 photos plus one video can get a name.
    for i in 1..=11 {
        s.source(
            &format!("IMG_20251211_1015{i:02}.jpg"),
            format!("p{i}").as_bytes(),
        );
    }
    s.source("VID_20251211_101500.mp4", b"video");
    s.init();
    // Existing day folder wins even below the 3-file threshold.
    s.source("IMG_20251208_101501.jpg", b"a");
    s.source("IMG_20251208_101502.jpg", b"b");
    fs::create_dir_all(
        s.root
            .join("Sift/Dates/SmartDays/2025/12-December/08-12-2025 Trip"),
    )
    .unwrap();

    let plan = s.json(&[
        "plan",
        "create",
        "--mode",
        "date.smart_days",
        "--day-name",
        "2025-12-11=Office party",
    ]);
    assert_eq!(plan["mode"], "date.smart_days");
    assert_eq!(plan["actions"]["move"], 19);
    let id = plan["plan_id"].as_str().unwrap();
    s.json(&["plan", "apply", id]);

    assert!(
        s.root
            .join("Sift/Dates/SmartDays/2025/12-December/IMG_20251210_101501.jpg")
            .is_file()
    );
    assert!(
        s.root
            .join("Sift/Dates/SmartDays/2025/12-December/09-12-2025/IMG_20251209_101501.jpg")
            .is_file()
    );
    assert!(s
        .root
        .join("Sift/Dates/SmartDays/2025/12-December/11-12-2025 Office party/IMG_20251211_101501.jpg")
        .is_file());
    assert!(s
        .root
        .join("Sift/Dates/SmartDays/2025/12-December/11-12-2025 Office party/VID_20251211_101500.mp4")
        .is_file());
    assert!(
        s.root
            .join("Sift/Dates/SmartDays/2025/12-December/08-12-2025 Trip/IMG_20251208_101501.jpg")
            .is_file()
    );
}

#[test]
fn undo_plan_restores_completed_operation_and_is_recorded() {
    let s = Sandbox::new("undo");
    s.source("IMG_20251209_101500.jpg", b"one");
    s.init();
    let (id, _) = s.plan_create();
    let applied = s.json(&["plan", "apply", &id]);
    let op = applied["operation_id"].as_str().unwrap();
    assert!(
        s.root
            .join("Sift/Dates/2025-12/week-2/IMG_20251209_101500.jpg")
            .is_file()
    );

    let dry = s.json(&["undo", "--op", op, "--dry-run"]);
    assert_eq!(dry["undo_of"], op);
    let undo_plan = dry["plan"]["plan_id"].as_str().unwrap();
    assert!(
        s.root
            .join("Sift/Dates/2025-12/week-2/IMG_20251209_101500.jpg")
            .is_file()
    );
    let report = s.json(&["plan", "apply", undo_plan]);
    assert_eq!(report["moved"], 1);
    assert!(s.root.join("Pictures/IMG_20251209_101500.jpg").is_file());
    assert!(
        !s.root
            .join("Sift/Dates/2025-12/week-2/IMG_20251209_101500.jpg")
            .exists()
    );

    let second = s.run(&["undo", "--op", op]);
    assert_json_error(&second, "conflict", 4);
}

#[test]
fn stale_revision_changed_source_and_occupied_destination_refuse_without_moves() {
    let stale = Sandbox::new("stale");
    stale.source("IMG_20261209_101500.jpg", b"one");
    stale.init();
    let (p1, _) = stale.plan_create();
    let (p2, _) = stale.plan_create();
    stale.json(&["plan", "apply", &p2]);
    let out = stale.run(&["plan", "apply", &p1]);
    assert_json_error(&out, "source_changed", 4);
    assert!(
        stale
            .root
            .join("Sift/Dates/2026-12/week-2/IMG_20261209_101500.jpg")
            .is_file()
    );

    let changed = Sandbox::new("changed");
    changed.source("IMG_20261209_101500.jpg", b"one");
    changed.init();
    let (id, _) = changed.plan_create();
    changed.source("IMG_20261209_101500.jpg", b"changed");
    let out = changed.run(&["plan", "apply", &id]);
    assert_json_error(&out, "source_changed", 4);
    assert_eq!(
        fs::read(changed.root.join("Pictures/IMG_20261209_101500.jpg")).unwrap(),
        b"changed"
    );

    let occupied = Sandbox::new("occupied");
    occupied.source("IMG_20261209_101500.jpg", b"one");
    occupied.source("IMG_20261210_101500.jpg", b"two");
    occupied.init();
    let (id, _) = occupied.plan_create();
    let dest_dir = occupied.root.join("Sift/Dates/2026-12/week-2");
    fs::create_dir_all(&dest_dir).unwrap();
    fs::write(dest_dir.join("IMG_20261209_101500.jpg"), b"other").unwrap();
    let out = occupied.run(&["plan", "apply", &id]);
    assert_json_error(&out, "conflict", 4);
    assert_eq!(
        fs::read(occupied.root.join("Pictures/IMG_20261209_101500.jpg")).unwrap(),
        b"one"
    );
    assert_eq!(
        fs::read(occupied.root.join("Pictures/IMG_20261210_101500.jpg")).unwrap(),
        b"two"
    );
    assert_eq!(
        fs::read(dest_dir.join("IMG_20261209_101500.jpg")).unwrap(),
        b"other"
    );
}

#[test]
fn tampered_plan_digest_is_rejected_and_legacy_file_is_not_read() {
    let s = Sandbox::new("digest");
    s.source("IMG_20261209_101500.jpg", b"one");
    s.init();
    let (id, _) = s.plan_create();
    let path = s.plan_file(&id);
    let text = fs::read_to_string(&path).unwrap();
    let tampered = text.replace("\"reason\": \"date.filename\"", "\"reason\": \"tampered\"");
    assert_ne!(tampered, text);
    fs::write(&path, tampered).unwrap();
    let out = s.run(&["plan", "apply", &id]);
    assert_json_error(&out, "source_changed", 4);
    assert!(s.root.join("Pictures/IMG_20261209_101500.jpg").is_file());

    let legacy = s.root.join("dates.plan.json");
    fs::write(&legacy, b"{\"schema_version\":1,\"digest\":\"x\"}").unwrap();
    let before = fs::read(&legacy).unwrap();
    let out = s.run(&["dates", "--plan", legacy.to_str().unwrap(), "--apply"]);
    assert_json_error(&out, "invalid_input", 2);
    assert_eq!(fs::read(&legacy).unwrap(), before);
}

#[test]
fn copied_library_keeps_plan_digest_and_relative_paths() {
    let s = Sandbox::new("copy");
    s.source("IMG_20261209_101500.jpg", b"one");
    s.init();
    let (id, summary) = s.plan_create();
    let digest = summary["digest"].as_str().unwrap().to_string();
    let copy = s.dir.join("copy");
    copy_tree(&s.root, &copy);
    let out = Command::new(env!("CARGO_BIN_EXE_sift"))
        .arg("--json")
        .arg("--library")
        .arg(&copy)
        .args(["plan", "show", &id])
        .output()
        .unwrap();
    let data = assert_json_ok(&out);
    assert_eq!(data["digest"], digest);
    let text =
        fs::read_to_string(copy.join("Sift/.sift/plans").join(format!("{id}.json"))).unwrap();
    assert!(!text.contains(s.root.to_str().unwrap()));
    assert!(text.contains("Pictures/IMG_20261209_101500.jpg"));
}

#[test]
fn scan_after_apply_and_cache_delete_keeps_revision() {
    let s = Sandbox::new("scan-apply");
    s.source("IMG_20261209_101500.jpg", b"one");
    s.init();
    assert_eq!(s.json(&["scan"])["revision"], 1);
    let (id, _) = s.plan_create();
    assert_eq!(s.json(&["plan", "apply", &id])["moved"], 1);
    let after_apply = s.json(&["scan"]);
    assert_eq!(after_apply["revision"], 2);
    assert_eq!(after_apply["revision_changed"], false);
    assert_eq!(after_apply["added"], 0);
    fs::remove_dir_all(s.dir.join("surface-cache")).unwrap();
    let rebuilt = s.json(&["scan"]);
    assert_eq!(rebuilt["revision"], 2);
    assert_eq!(rebuilt["revision_changed"], false);
    assert_eq!(rebuilt["added"], 0);
    assert_eq!(rebuilt["files"], 1);
}

#[cfg(unix)]
#[test]
fn failed_apply_returns_partial_envelope_and_keeps_revision() {
    use std::os::unix::fs::PermissionsExt;

    let s = Sandbox::new("partial");
    s.source("IMG_20261209_101500.jpg", b"one");
    s.init();
    let (id, _) = s.plan_create();
    let dates = s.root.join("Sift/Dates");
    fs::create_dir_all(&dates).unwrap();
    fs::set_permissions(&dates, fs::Permissions::from_mode(0o555)).unwrap();
    let probe = dates.join("probe");
    if fs::write(&probe, b"x").is_ok() {
        let _ = fs::remove_file(&probe);
        let _ = fs::set_permissions(&dates, fs::Permissions::from_mode(0o755));
        return;
    }
    let out = s.run(&["plan", "apply", &id]);
    let _ = fs::set_permissions(&dates, fs::Permissions::from_mode(0o755));
    assert_eq!(
        out.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let value = parse_one_json(&out.stdout);
    assert_eq!(value["ok"], false);
    assert_eq!(value["partial"], true);
    assert_eq!(value["errors"][0]["code"], "permission");
    assert!(value["errors"][0]["path"].is_string());
    assert_eq!(value["errors"][0]["stage"], "move");
    assert!(value["errors"][0]["retryable"].is_boolean());
    assert!(value["errors"][0]["hint"].is_string());
    assert_eq!(value["data"]["state"], "failed");
    assert_eq!(value["data"]["failed"], 1);
    assert_eq!(
        fs::read_to_string(s.root.join("Sift/.sift/revision"))
            .unwrap()
            .trim(),
        "0"
    );
}

#[cfg(unix)]
#[test]
fn partial_apply_keeps_completed_moves_and_reports_them() {
    use std::os::unix::fs::PermissionsExt;

    let s = Sandbox::new("partial-moves");
    s.source("IMG_20261209_101500.jpg", b"one");
    s.source("IMG_20261216_101500.jpg", b"two");
    s.init();
    let (id, _) = s.plan_create();
    let blocked = s.root.join("Sift/Dates/2026-12/week-3");
    fs::create_dir_all(&blocked).unwrap();
    fs::set_permissions(&blocked, fs::Permissions::from_mode(0o555)).unwrap();
    let probe = blocked.join("probe");
    if fs::write(&probe, b"x").is_ok() {
        let _ = fs::remove_file(&probe);
        let _ = fs::set_permissions(&blocked, fs::Permissions::from_mode(0o755));
        return;
    }
    let out = s.run(&["plan", "apply", &id]);
    let _ = fs::set_permissions(&blocked, fs::Permissions::from_mode(0o755));
    assert_eq!(
        out.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let value = parse_one_json(&out.stdout);
    assert_eq!(value["ok"], false);
    assert_eq!(value["partial"], true);
    assert_eq!(value["data"]["state"], "partial");
    assert_eq!(value["data"]["moved"], 1);
    assert_eq!(value["data"]["failed"], 1);
    assert_eq!(value["errors"][0]["code"], "permission");
    assert!(
        s.root
            .join("Sift/Dates/2026-12/week-2/IMG_20261209_101500.jpg")
            .is_file()
    );
    assert!(s.root.join("Pictures/IMG_20261216_101500.jpg").is_file());
    assert_eq!(
        fs::read_to_string(s.root.join("Sift/.sift/revision"))
            .unwrap()
            .trim(),
        "1"
    );
}

#[test]
fn newer_schema_is_read_only_for_info_and_refuses_mutations() {
    let s = Sandbox::new("newer");
    s.source("IMG_20261209_101500.jpg", b"one");
    s.init();
    let meta_path = s.root.join("Sift/.sift/library.json");
    let mut meta: Value = serde_json::from_slice(&fs::read(&meta_path).unwrap()).unwrap();
    meta["schema_version"] = serde_json::json!(99);
    meta["future_field"] = serde_json::json!(true);
    let bytes = serde_json::to_vec_pretty(&meta).unwrap();
    fs::write(&meta_path, &bytes).unwrap();

    let info = s.json(&["library", "info"]);
    assert_eq!(info["read_only"], true);
    assert_eq!(info["update_required"], true);
    assert_eq!(info["schema_version"], 99);
    assert_eq!(info["library"]["future_field"], true);

    let out = s.run(&["plan", "create", "--mode", "date"]);
    let value = assert_json_error(&out, "invalid_input", 2);
    assert!(
        value["errors"][0]["error"]
            .as_str()
            .unwrap()
            .contains("newer")
    );
    assert_eq!(fs::read(&meta_path).unwrap(), bytes);
}

#[test]
fn copied_library_plan_digest_matches_at_second_path() {
    let s = Sandbox::new("digest-paths");
    s.source("IMG_20261209_101500.jpg", b"one");
    s.init();
    let copy = s.dir.join("copy");
    copy_tree(&s.root, &copy);
    let (_, original) = s.plan_create();
    let out = Command::new(env!("CARGO_BIN_EXE_sift"))
        .arg("--json")
        .arg("--library")
        .arg(&copy)
        .args(["plan", "create", "--mode", "date"])
        .output()
        .unwrap();
    let copied = assert_json_ok(&out);
    assert_eq!(copied["digest"], original["digest"]);
}

#[cfg(unix)]
#[test]
fn symlink_destination_component_refuses_apply() {
    let s = Sandbox::new("symlink");
    s.source("IMG_20261209_101500.jpg", b"one");
    s.init();
    let (id, _) = s.plan_create();
    let dates = s.root.join("Sift/Dates");
    let outside = s.dir.join("outside");
    fs::create_dir_all(&dates).unwrap();
    fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, dates.join("2026-12")).unwrap();
    let out = s.run(&["plan", "apply", &id]);
    assert_json_error(&out, "conflict", 4);
    assert!(s.root.join("Pictures/IMG_20261209_101500.jpg").is_file());
    assert!(fs::read_dir(&outside).unwrap().next().is_none());
}

#[cfg(unix)]
#[test]
fn invalid_utf8_filename_fails_plan_create_without_moving() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let s = Sandbox::new("utf8");
    s.init();
    let name = OsString::from_vec(b"bad_\xff.jpg".to_vec());
    let path = s.root.join("Pictures").join(name);
    fs::write(&path, b"one").unwrap();
    let out = s.run(&["plan", "create", "--mode", "date"]);
    assert_json_error(&out, "invalid_input", 2);
    assert!(path.is_file());
}

#[test]
fn case_only_destination_collision_refuses_apply() {
    let s = Sandbox::new("case");
    s.source("IMG_20261209_101500.jpg", b"one");
    s.init();
    let (id, _) = s.plan_create();
    let parent = s.root.join("Sift/Dates/2026-12");
    fs::create_dir_all(parent.join("WEEK-2")).unwrap();
    let out = s.run(&["plan", "apply", &id]);
    assert_json_error(&out, "conflict", 4);
    assert!(s.root.join("Pictures/IMG_20261209_101500.jpg").is_file());
}

#[test]
fn cache_deletion_does_not_break_undo() {
    let s = Sandbox::new("cache-undo");
    s.source("IMG_20261209_101500.jpg", b"one");
    s.init();
    s.json(&["scan"]);
    let (id, _) = s.plan_create();
    let applied = s.json(&["plan", "apply", &id]);
    let op = applied["operation_id"].as_str().unwrap().to_string();
    fs::remove_dir_all(s.dir.join("surface-cache")).unwrap();
    let dry = s.json(&["undo", "--op", &op, "--dry-run"]);
    let undo_id = dry["plan"]["plan_id"].as_str().unwrap().to_string();
    let report = s.json(&["plan", "apply", &undo_id]);
    assert_eq!(report["moved"], 1);
    assert!(s.root.join("Pictures/IMG_20261209_101500.jpg").is_file());
}

#[test]
fn lock_held_returns_catalog_busy() {
    let s = Sandbox::new("busy");
    s.source("IMG_20261209_101500.jpg", b"one");
    s.init();
    let lock = s.root.join("Sift/.sift/lock");
    fs::create_dir_all(&lock).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    fs::write(
        lock.join("owner.json"),
        format!("{{\"token\":\"test\",\"updated_ms\":{now}}}"),
    )
    .unwrap();
    let out = s.run(&["plan", "create", "--mode", "date"]);
    assert_json_error(&out, "catalog_busy", 1);
    assert!(s.root.join("Pictures/IMG_20261209_101500.jpg").is_file());
}

fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let to = dst.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &to);
        } else {
            let meta = entry.metadata().unwrap();
            fs::copy(entry.path(), &to).unwrap();
            let file = fs::OpenOptions::new().write(true).open(&to).unwrap();
            file.set_times(fs::FileTimes::new().set_modified(meta.modified().unwrap()))
                .unwrap();
        }
    }
}

#[test]
fn cli_history_lists_the_journal_operation() {
    let s = Sandbox::new("history");
    s.source("IMG_20251209_101500.jpg", b"one");
    s.init();
    let (id, _) = s.plan_create();
    let applied = s.json(&["plan", "apply", &id]);
    let op = applied["operation_id"].as_str().unwrap();
    let history = s.json(&["history"]);
    let operations = history["operations"].as_array().unwrap();
    assert_eq!(operations.len(), 1);
    assert_eq!(operations[0]["op_id"], op);
    assert_eq!(operations[0]["state"], "applied");
    assert_eq!(operations[0]["counts"]["moved"], 1);
}
