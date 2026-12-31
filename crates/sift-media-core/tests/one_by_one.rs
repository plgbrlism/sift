use std::fs::{self, File, FileTimes};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sift_media_core::library::Library;
use sift_media_core::modes_one_by_one::{OneByOneSession, one_by_one_queue};
use sift_media_core::plan::PathScope;
use sift_media_core::plan_apply::apply_plan;
use sift_media_core::undo_plan::prepare_undo;

fn unique(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "sift-one-{tag}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&d).unwrap();
    d
}

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, bytes).unwrap();
    let f = File::options().write(true).open(&p).unwrap();
    f.set_times(
        FileTimes::new().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
    )
    .unwrap();
}

fn make_lib(tag: &str) -> PathBuf {
    let root = unique(tag).join("library");
    fs::create_dir_all(&root).unwrap();
    Library::init(&root, Some("Test"), "UTC").unwrap();
    root
}

#[test]
fn queue_excludes_managed_protected_slots_and_not_needed() {
    let root = make_lib("queue");
    put(&root, "Pictures/a.jpg", b"a");
    put(&root, "Pictures/b.txt", b"b");
    put(&root, "Sift/Dates/2024/c.jpg", b"c");
    put(&root, "Sift/Trash/d.jpg", b"d");
    put(&root, "Sift/Unknown/e.jpg", b"e");
    put(&root, "Sift/OneByOne/Not needed/f.jpg", b"f");
    put(&root, "Inbox/slot.jpg", b"s");
    // Add a saved slot folder.
    let meta_path = root.join("Sift/.sift/library.json");
    let mut meta: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&meta_path).unwrap()).unwrap();
    meta["one_by_one_slots"] =
        serde_json::json!([{"name":"Inbox","path":"Inbox","scope":"library"}]);
    fs::write(
        &meta_path,
        serde_json::to_string_pretty(&meta).unwrap() + "\n",
    )
    .unwrap();
    let lib = Library::open(&root).unwrap();
    let q = one_by_one_queue(&lib, false, &[]).unwrap();
    let names: Vec<_> = q.iter().map(|p| p.as_str().to_string()).collect();
    assert_eq!(names, vec!["Pictures/a.jpg", "Pictures/b.txt"]);
    let q2 = one_by_one_queue(&lib, true, &[]).unwrap();
    let names2: Vec<_> = q2.iter().map(|p| p.as_str().to_string()).collect();
    assert!(names2.contains(&"Sift/Dates/2024/c.jpg".to_string()));
    assert!(!names2.iter().any(|p| p.starts_with("Sift/Trash")
        || p.starts_with("Sift/OneByOne")
        || p.starts_with("Inbox")));
}

#[test]
fn session_moves_undo_last_and_history_undo_restores() {
    let root = make_lib("session");
    put(&root, "Pictures/a.jpg", b"alpha");
    let lib = Library::open_for_write(&root).unwrap();
    let mut s =
        OneByOneSession::new(lib, false, vec![("Archive".into(), "Archive".into())]).unwrap();
    let out = s.move_to(Some("Archive"), false).unwrap();
    assert!(out.moved);
    assert!(root.join("Archive/a.jpg").is_file());
    assert!(!root.join("Pictures/a.jpg").exists());
    let back = s.undo_last().unwrap().unwrap();
    assert_eq!(back, "Pictures/a.jpg");
    assert!(root.join("Pictures/a.jpg").is_file());
    let out = s.move_to(Some("Archive"), false).unwrap();
    assert!(out.moved);
    let op = s.done().unwrap().unwrap();
    drop(s);
    let lib = Library::open_for_write(&root).unwrap();
    let (orig, plan) = prepare_undo(&lib, Some(&op)).unwrap();
    assert_eq!(orig, op);
    assert_eq!(plan.items.len(), 1);
    assert_eq!(plan.items[0].destination.as_str(), "Pictures/a.jpg");
    apply_plan(&lib, &plan.plan_id).unwrap();
    assert!(root.join("Pictures/a.jpg").is_file());
    assert!(!root.join("Archive/a.jpg").exists());
}

#[test]
fn external_move_journals_scope_and_undo_reports_missing_target() {
    let root = make_lib("external");
    put(&root, "Pictures/a.jpg", b"external");
    let ext = unique("external-target");
    let lib = Library::open_for_write(&root).unwrap();
    let mut s = OneByOneSession::new(
        lib,
        false,
        vec![("Out".into(), ext.to_string_lossy().to_string())],
    )
    .unwrap();
    let out = s.move_to(Some("Out"), false).unwrap();
    assert_eq!(out.scope, PathScope::External);
    assert!(ext.join("a.jpg").is_file());
    let op = s.done().unwrap().unwrap();
    drop(s);
    let lib = Library::open_for_write(&root).unwrap();
    let (_orig, plan) = prepare_undo(&lib, Some(&op)).unwrap();
    assert_eq!(plan.items[0].source_scope, PathScope::External);
    assert_eq!(plan.items[0].destination_scope, PathScope::Library);
    assert!(
        plan.items[0]
            .source_external
            .as_deref()
            .unwrap()
            .ends_with("a.jpg")
    );
    apply_plan(&lib, &plan.plan_id).unwrap();
    assert!(root.join("Pictures/a.jpg").is_file());
    assert!(!ext.join("a.jpg").exists());
    drop(lib);

    // Move out again, then remove the external file before undo.
    let lib = Library::open_for_write(&root).unwrap();
    let mut s = OneByOneSession::new(
        lib,
        false,
        vec![("Out".into(), ext.to_string_lossy().to_string())],
    )
    .unwrap();
    s.move_to(Some("Out"), false).unwrap();
    let op2 = s.done().unwrap().unwrap();
    drop(s);
    fs::remove_file(ext.join("a.jpg")).unwrap();
    let lib2 = Library::open_for_write(&root).unwrap();
    let (_orig2, plan2) = prepare_undo(&lib2, Some(&op2)).unwrap();
    assert_eq!(
        plan2.items[0].action,
        sift_media_core::plan::PlanAction::Blocked
    );
    assert!(plan2.warnings.iter().any(|w| w.contains("missing")));
}

#[test]
fn not_needed_folder_stays_inside_managed_tree() {
    let root = make_lib("notneeded");
    put(&root, "Pictures/a.txt", b"text");
    let lib = Library::open_for_write(&root).unwrap();
    let mut s = OneByOneSession::new(lib, false, vec![]).unwrap();
    let out = s.move_to(None, true).unwrap();
    assert!(out.moved);
    assert_eq!(out.destination, "Sift/OneByOne/Not needed/a.txt");
    assert!(root.join("Sift/OneByOne/Not needed/a.txt").is_file());
    assert!(!root.join("Not needed").exists());
    let _ = s.done().unwrap();
}
