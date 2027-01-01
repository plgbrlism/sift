use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use sift_media_core::duplicate::{create_clean_plan, create_dedup_plan};
use sift_media_core::journal::{
    EntryRecord, OperationRecord, append_entry, append_operation, read_entries, read_operations,
};
use sift_media_core::library::Library;
use sift_media_core::plan::{CleanItem, PlanFile, PlanStatus, replace_plan};
use sift_media_core::plan_apply::apply_plan;
use sift_media_core::portable_trash::{self, TrashState};
use sift_media_core::trash_flow::{create_restore_plan, preview_empty_trash};
use sift_media_core::undo_plan::prepare_undo;

fn tmp(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "sift-trash-crash-{tag}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(root.join("Pictures")).unwrap();
    root
}

fn setup_clean(tag: &str) -> (PathBuf, Library, PlanFile, CleanItem, Vec<u8>, Vec<u8>) {
    let root = tmp(tag);
    fs::write(root.join("Pictures/a.jpg"), b"same-photo").unwrap();
    fs::write(root.join("Pictures/b.jpg"), b"same-photo").unwrap();
    Library::init(&root, None, "UTC").unwrap();
    let cache = root.join("cache");
    let lib = Library::open_for_write(&root).unwrap();
    let dedup = create_dedup_plan(&lib, &cache, &["exact".to_string()]).unwrap();
    let clean = create_clean_plan(&lib, &dedup.plan_id).unwrap();
    let item = clean.clean.as_ref().unwrap().items[0].clone();
    let keeper = fs::read(root.join("Pictures/a.jpg")).unwrap();
    let copy = fs::read(root.join("Pictures/b.jpg")).unwrap();
    (root, lib, clean, item, keeper, copy)
}

fn begin(lib: &Library, plan: &PlanFile, op_id: &str, kind: &str) {
    let mut applying = plan.clone();
    applying.status = PlanStatus::Applying;
    applying.operation_id = Some(op_id.to_string());
    replace_plan(lib, &applying).unwrap();
    append_operation(lib, |_| {
        Ok(OperationRecord {
            seq: 0,
            op_id: op_id.into(),
            record: "start".into(),
            kind: kind.into(),
            mode: None,
            plan_id: plan.plan_id.clone(),
            plan_digest: plan.digest.clone(),
            state: "applying".into(),
            revision: plan.base_revision + 1,
            started: "2026-12-31T00:00:00Z".into(),
            finished: None,
            counts: BTreeMap::new(),
            checksum: String::new(),
        })
    })
    .unwrap();
}

fn intent(lib: &Library, op_id: &str, kind: &str, item_id: &str, src: &str, dst: &str, hash: &str) {
    append_entry(lib, |_| {
        Ok(EntryRecord {
            seq: 0,
            op_id: op_id.into(),
            kind: kind.into(),
            phase: "intent".into(),
            item_id: item_id.into(),
            path_scope: "library".into(),
            src: Some(src.into()),
            dst: Some(dst.into()),
            hash: Some(hash.into()),
            status: None,
            error: None,
            ts: "2026-12-31T00:00:00Z".into(),
            checksum: String::new(),
        })
    })
    .unwrap();
}

fn latest_op(lib: &Library, op_id: &str) -> OperationRecord {
    read_operations(lib)
        .unwrap()
        .into_iter()
        .rfind(|r| r.op_id == op_id)
        .unwrap()
}

fn result_rows(lib: &Library, op_id: &str) -> Vec<EntryRecord> {
    read_entries(lib)
        .unwrap()
        .into_iter()
        .filter(|e| e.op_id == op_id && e.phase == "result")
        .collect()
}

#[test]
fn crash_after_intent_before_move_keeps_source_and_keeper() {
    let (root, lib, plan, item, keeper, copy) = setup_clean("intent");
    let op_id = "op-crash-intent";
    begin(&lib, &plan, op_id, "clean");
    intent(
        &lib,
        op_id,
        "clean",
        &item.item_id,
        item.source.as_str(),
        item.trash_path.as_str(),
        &item.content_hash,
    );
    drop(lib);
    let reopened = Library::open_for_write(&root).unwrap();
    assert_eq!(fs::read(root.join("Pictures/a.jpg")).unwrap(), keeper);
    assert_eq!(fs::read(root.join("Pictures/b.jpg")).unwrap(), copy);
    assert!(!reopened.to_absolute(&item.trash_path).exists());
    assert!(
        portable_trash::read_sidecar(&reopened, &item.trash_id)
            .unwrap()
            .is_none()
    );
    assert_eq!(latest_op(&reopened, op_id).state, "partial");
    let results = result_rows(&reopened, op_id);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].status.as_deref(), Some("failed"));
    assert_eq!(preview_empty_trash(&reopened, None).unwrap().items, 0);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn crash_after_prepared_sidecar_before_move_removes_orphan_sidecar() {
    let (root, lib, plan, item, keeper, copy) = setup_clean("prepared");
    let op_id = "op-crash-prepared";
    begin(&lib, &plan, op_id, "clean");
    intent(
        &lib,
        op_id,
        "clean",
        &item.item_id,
        item.source.as_str(),
        item.trash_path.as_str(),
        &item.content_hash,
    );
    portable_trash::ensure_trash_dir(&lib, &item.trash_id).unwrap();
    let sidecar = portable_trash::new_sidecar(&item, &plan, op_id).unwrap();
    portable_trash::write_sidecar_new(&lib, &sidecar).unwrap();
    drop(lib);
    let reopened = Library::open_for_write(&root).unwrap();
    assert_eq!(fs::read(root.join("Pictures/a.jpg")).unwrap(), keeper);
    assert_eq!(fs::read(root.join("Pictures/b.jpg")).unwrap(), copy);
    assert!(!reopened.to_absolute(&item.trash_path).exists());
    assert!(
        portable_trash::read_sidecar(&reopened, &item.trash_id)
            .unwrap()
            .is_none()
    );
    let trash_dir = root.join(".sift/Trash").join(&item.trash_id);
    assert!(!trash_dir.exists());
    assert_eq!(latest_op(&reopened, op_id).state, "partial");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn crash_after_move_before_sidecar_update_settles_and_undo_restores() {
    let (root, lib, plan, item, keeper, copy) = setup_clean("moved");
    let op_id = "op-crash-moved";
    begin(&lib, &plan, op_id, "clean");
    intent(
        &lib,
        op_id,
        "clean",
        &item.item_id,
        item.source.as_str(),
        item.trash_path.as_str(),
        &item.content_hash,
    );
    portable_trash::ensure_trash_dir(&lib, &item.trash_id).unwrap();
    let sidecar = portable_trash::new_sidecar(&item, &plan, op_id).unwrap();
    portable_trash::write_sidecar_new(&lib, &sidecar).unwrap();
    let src = root.join(item.source.as_str());
    let dst = root.join(item.trash_path.as_str());
    fs::rename(&src, &dst).unwrap();
    drop(lib);
    let reopened = Library::open_for_write(&root).unwrap();
    assert_eq!(fs::read(root.join("Pictures/a.jpg")).unwrap(), keeper);
    assert!(!root.join("Pictures/b.jpg").exists());
    assert_eq!(
        fs::read(reopened.to_absolute(&item.trash_path)).unwrap(),
        copy
    );
    let sidecar = portable_trash::read_sidecar(&reopened, &item.trash_id)
        .unwrap()
        .unwrap();
    assert_eq!(sidecar.state, TrashState::Trashed);
    let results = result_rows(&reopened, op_id);
    assert_eq!(results[0].status.as_deref(), Some("ok"));
    assert_eq!(latest_op(&reopened, op_id).state, "partial");
    assert_eq!(preview_empty_trash(&reopened, None).unwrap().items, 1);
    let (_original, undo_plan) = prepare_undo(&reopened, Some(op_id)).unwrap();
    let report = apply_plan(&reopened, &undo_plan.plan_id).unwrap();
    assert_eq!(report.failed, 0);
    assert_eq!(fs::read(root.join("Pictures/b.jpg")).unwrap(), copy);
    assert_eq!(fs::read(root.join("Pictures/a.jpg")).unwrap(), keeper);
    assert_eq!(
        portable_trash::read_sidecar(&reopened, &item.trash_id)
            .unwrap()
            .unwrap()
            .state,
        TrashState::Restored
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn crash_with_source_and_trash_both_present_never_deletes_source_or_keeper() {
    let (root, lib, plan, item, keeper, copy) = setup_clean("both");
    let op_id = "op-crash-both";
    begin(&lib, &plan, op_id, "clean");
    intent(
        &lib,
        op_id,
        "clean",
        &item.item_id,
        item.source.as_str(),
        item.trash_path.as_str(),
        &item.content_hash,
    );
    portable_trash::ensure_trash_dir(&lib, &item.trash_id).unwrap();
    let sidecar = portable_trash::new_sidecar(&item, &plan, op_id).unwrap();
    portable_trash::write_sidecar_new(&lib, &sidecar).unwrap();
    let src = root.join(item.source.as_str());
    let dst = root.join(item.trash_path.as_str());
    fs::copy(&src, &dst).unwrap();
    assert!(src.is_file());
    drop(lib);
    let reopened = Library::open_for_write(&root).unwrap();
    assert_eq!(fs::read(root.join("Pictures/a.jpg")).unwrap(), keeper);
    assert_eq!(fs::read(root.join("Pictures/b.jpg")).unwrap(), copy);
    assert_eq!(
        fs::read(reopened.to_absolute(&item.trash_path)).unwrap(),
        copy
    );
    let sidecar = portable_trash::read_sidecar(&reopened, &item.trash_id)
        .unwrap()
        .unwrap();
    assert_eq!(sidecar.state, TrashState::Prepared);
    assert_eq!(preview_empty_trash(&reopened, None).unwrap().items, 0);
    let results = result_rows(&reopened, op_id);
    assert_eq!(results[0].status.as_deref(), Some("failed"));
    let _ = fs::remove_dir_all(root);
}

fn applied_trash(tag: &str) -> (PathBuf, Library, CleanItem, String) {
    let (root, lib, clean, item, _keeper, _copy) = setup_clean(tag);
    let report = apply_plan(&lib, &clean.plan_id).unwrap();
    (root, lib, item, report.operation_id)
}

#[test]
fn crash_during_restore_before_move_keeps_trash_and_sidecar() {
    let (root, lib, item, _clean_op) = applied_trash("restore-intent");
    assert!(!root.join("Pictures/b.jpg").exists());
    let restore = create_restore_plan(&lib, std::slice::from_ref(&item.trash_id)).unwrap();
    let op_id = "op-crash-restore-intent";
    begin(&lib, &restore, op_id, "restore");
    intent(
        &lib,
        op_id,
        "restore",
        &restore.restore.as_ref().unwrap().items[0].item_id.clone(),
        item.trash_path.as_str(),
        item.source.as_str(),
        &item.content_hash,
    );
    drop(lib);
    let reopened = Library::open_for_write(&root).unwrap();
    assert!(!root.join("Pictures/b.jpg").exists());
    assert!(reopened.to_absolute(&item.trash_path).is_file());
    assert_eq!(
        portable_trash::read_sidecar(&reopened, &item.trash_id)
            .unwrap()
            .unwrap()
            .state,
        TrashState::Trashed
    );
    assert_eq!(latest_op(&reopened, op_id).state, "partial");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn crash_during_restore_after_move_before_sidecar_update_settles_restored() {
    let (root, lib, item, _clean_op) = applied_trash("restore-moved");
    let restore = create_restore_plan(&lib, std::slice::from_ref(&item.trash_id)).unwrap();
    let op_id = "op-crash-restore-moved";
    let restore_item = restore.restore.as_ref().unwrap().items[0].clone();
    begin(&lib, &restore, op_id, "restore");
    intent(
        &lib,
        op_id,
        "restore",
        &restore_item.item_id,
        item.trash_path.as_str(),
        item.source.as_str(),
        &item.content_hash,
    );
    let mut sidecar = portable_trash::read_sidecar(&lib, &item.trash_id)
        .unwrap()
        .unwrap();
    sidecar.state = TrashState::Restoring;
    portable_trash::replace_sidecar(&lib, &sidecar).unwrap();
    fs::rename(
        root.join(item.trash_path.as_str()),
        root.join(item.source.as_str()),
    )
    .unwrap();
    drop(lib);
    let reopened = Library::open_for_write(&root).unwrap();
    assert_eq!(
        fs::read(root.join("Pictures/b.jpg")).unwrap(),
        b"same-photo"
    );
    assert!(!reopened.to_absolute(&item.trash_path).exists());
    assert_eq!(
        portable_trash::read_sidecar(&reopened, &item.trash_id)
            .unwrap()
            .unwrap()
            .state,
        TrashState::Restored
    );
    assert_eq!(
        result_rows(&reopened, op_id)[0].status.as_deref(),
        Some("ok")
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn crash_during_restore_with_both_locations_keeps_both() {
    let (root, lib, item, _clean_op) = applied_trash("restore-both");
    let restore = create_restore_plan(&lib, std::slice::from_ref(&item.trash_id)).unwrap();
    let op_id = "op-crash-restore-both";
    let restore_item = restore.restore.as_ref().unwrap().items[0].clone();
    begin(&lib, &restore, op_id, "restore");
    intent(
        &lib,
        op_id,
        "restore",
        &restore_item.item_id,
        item.trash_path.as_str(),
        item.source.as_str(),
        &item.content_hash,
    );
    let mut sidecar = portable_trash::read_sidecar(&lib, &item.trash_id)
        .unwrap()
        .unwrap();
    sidecar.state = TrashState::Restoring;
    portable_trash::replace_sidecar(&lib, &sidecar).unwrap();
    fs::copy(
        root.join(item.trash_path.as_str()),
        root.join(item.source.as_str()),
    )
    .unwrap();
    drop(lib);
    let reopened = Library::open_for_write(&root).unwrap();
    assert_eq!(
        fs::read(root.join("Pictures/b.jpg")).unwrap(),
        b"same-photo"
    );
    assert_eq!(
        fs::read(reopened.to_absolute(&item.trash_path)).unwrap(),
        b"same-photo"
    );
    assert_eq!(
        portable_trash::read_sidecar(&reopened, &item.trash_id)
            .unwrap()
            .unwrap()
            .state,
        TrashState::Restoring
    );
    assert_eq!(
        result_rows(&reopened, op_id)[0].status.as_deref(),
        Some("failed")
    );
    let _ = fs::remove_dir_all(root);
}
