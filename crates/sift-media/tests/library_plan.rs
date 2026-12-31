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

fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let to = dst.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), to).unwrap();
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
