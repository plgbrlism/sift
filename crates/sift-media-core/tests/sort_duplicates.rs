use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use sift_media_core::duplicate::attach_exact_duplicates;
use sift_media_core::journal::read_operations;
use sift_media_core::library::Library;
use sift_media_core::library_scan::scan_library;
use sift_media_core::modes::create_date_calendar_plan;
use sift_media_core::plan::{Granularity, Layout, PlanAction, store_new_plan};
use sift_media_core::plan_apply::apply_plan;
use sift_media_core::undo_plan::prepare_undo;

fn setup(tag: &str) -> (PathBuf, Library, PathBuf) {
    let root = std::env::temp_dir().join(format!(
        "sift-sort-dup-{tag}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(root.join("Pictures")).unwrap();
    fs::write(root.join("Pictures/a.jpg"), b"identical-photo-bytes").unwrap();
    fs::write(root.join("Pictures/b.jpg"), b"identical-photo-bytes").unwrap();
    Library::init(&root, None, "UTC").unwrap();
    let cache = root.join("cache");
    let lib = Library::open_for_write(&root).unwrap();
    (root, lib, cache)
}

#[test]
fn one_sort_plan_apply_and_undo_cover_moves_and_exact_duplicates() {
    let (root, lib, cache) = setup("combined");
    scan_library(&lib, &cache).unwrap();
    let mut plan = create_date_calendar_plan(&lib, Granularity::Year, Layout::Flat).unwrap();
    attach_exact_duplicates(&lib, &cache, &mut plan).unwrap();
    assert!(plan.exact_cleanup_active());
    assert_eq!(plan.clean.as_ref().unwrap().items.len(), 1);
    let copy = plan.clean.as_ref().unwrap().items[0].source.clone();
    assert_eq!(
        plan.items
            .iter()
            .find(|item| item.source == copy)
            .unwrap()
            .action,
        PlanAction::Exclude
    );
    store_new_plan(&lib, &plan).unwrap();

    let report = apply_plan(&lib, &plan.plan_id).unwrap();
    assert_eq!(report.failed, 0);
    assert_eq!(report.duplicates, 1);
    assert_eq!(report.state, "applied");
    assert!(!root.join("Pictures/b.jpg").exists());
    assert!(!root.join("Pictures/a.jpg").exists());
    let applied = read_operations(&lib).unwrap();
    let starts: Vec<_> = applied
        .iter()
        .filter(|op| op.record == "start" && op.plan_id == plan.plan_id)
        .collect();
    assert_eq!(starts.len(), 1);

    let (undo_of, undo_plan) = prepare_undo(&lib, Some(&report.operation_id)).unwrap();
    assert_eq!(undo_of, report.operation_id);
    let undo = apply_plan(&lib, &undo_plan.plan_id).unwrap();
    assert_eq!(undo.failed, 0);
    assert_eq!(undo.state, "applied");
    assert!(root.join("Pictures/a.jpg").is_file());
    assert!(root.join("Pictures/b.jpg").is_file());
    assert_eq!(
        fs::read(root.join("Pictures/b.jpg")).unwrap(),
        b"identical-photo-bytes"
    );
    let stored = sift_media_core::plan::load_stored_plan(&lib, &plan.plan_id).unwrap();
    assert_eq!(stored.status, sift_media_core::plan::PlanStatus::Applied);
}

#[test]
fn editing_duplicate_toggle_keeps_copies_as_moves_and_can_restore_cleanup() {
    use sift_media_core::plan::load_stored_plan;
    use sift_media_core::plan_edit::{EditRequest, edit_plan};

    let (root, lib, cache) = setup("toggle");
    scan_library(&lib, &cache).unwrap();
    let mut plan = create_date_calendar_plan(&lib, Granularity::Year, Layout::Flat).unwrap();
    attach_exact_duplicates(&lib, &cache, &mut plan).unwrap();
    store_new_plan(&lib, &plan).unwrap();

    let kept = edit_plan(
        &lib,
        &plan.plan_id,
        &EditRequest {
            remove_exact_duplicates: Some(false),
            ..EditRequest::default()
        },
    )
    .unwrap();
    assert!(!kept.exact_cleanup_active());
    assert_eq!(
        kept.items
            .iter()
            .filter(|item| item.action == PlanAction::Move)
            .count(),
        2
    );
    let restored = edit_plan(
        &lib,
        &plan.plan_id,
        &EditRequest {
            remove_exact_duplicates: Some(true),
            ..EditRequest::default()
        },
    )
    .unwrap();
    assert!(restored.exact_cleanup_active());
    let report = apply_plan(&lib, &plan.plan_id).unwrap();
    assert_eq!(report.failed, 0);
    assert_eq!(report.duplicates, 1);
    assert_eq!(
        load_stored_plan(&lib, &plan.plan_id).unwrap().status,
        sift_media_core::plan::PlanStatus::Applied
    );
    assert!(!root.join("Pictures/b.jpg").exists());
}

#[test]
fn rescan_reuses_catalog_hash_when_size_and_mtime_match() {
    let (root, lib, cache) = setup("cache");
    let first = scan_library(&lib, &cache).unwrap();
    assert_eq!(first.files, 2);

    let path = root.join("Pictures/a.jpg");
    let original_mtime = fs::metadata(&path).unwrap().modified().unwrap();
    let same_length = vec![b'Z'; b"identical-photo-bytes".len()];
    fs::write(&path, &same_length).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(original_mtime)
        .unwrap();

    let second = scan_library(&lib, &cache).unwrap();
    assert_eq!(second.changed, 0);
    assert_eq!(second.revision, first.revision);
}
