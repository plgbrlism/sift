use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use sift_media_core::date_plan::create_date_plan;
use sift_media_core::journal::{
    EntryRecord, OperationRecord, append_entry, append_operation, read_operations,
};
use sift_media_core::library::Library;
use sift_media_core::plan::{
    Granularity, Layout, PlanFile, PlanStatus, load_stored_plan, replace_plan, store_new_plan,
};
use sift_media_core::plan_apply::apply_plan;
use sift_media_core::undo_plan::prepare_undo;

fn fixture(tag: &str) -> (PathBuf, Library) {
    let root = std::env::temp_dir().join(format!(
        "sift-crash-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(root.join("Pictures")).unwrap();
    fs::write(
        root.join("Pictures/IMG_20261209_101500.jpg"),
        b"photo-bytes",
    )
    .unwrap();
    Library::init(&root, None, "UTC").unwrap();
    let lib = Library::open_for_write(&root).unwrap();
    let plan = create_date_plan(&lib, Granularity::Week, Layout::Flat).unwrap();
    store_new_plan(&lib, &plan).unwrap();
    (root, lib)
}

fn begin(lib: &Library, plan: &mut PlanFile, op_id: &str) {
    plan.status = PlanStatus::Applying;
    plan.operation_id = Some(op_id.into());
    replace_plan(lib, plan).unwrap();
    append_operation(lib, |_| {
        Ok(OperationRecord {
            seq: 0,
            op_id: op_id.into(),
            record: "start".into(),
            kind: "sort".into(),
            mode: Some("date.calendar".into()),
            plan_id: plan.plan_id.clone(),
            plan_digest: plan.digest.clone(),
            state: "applying".into(),
            revision: plan.base_revision,
            started: "2026-12-31T00:00:00Z".into(),
            finished: None,
            counts: BTreeMap::new(),
            checksum: String::new(),
        })
    })
    .unwrap();
}

fn intent(lib: &Library, op_id: &str, plan: &PlanFile) {
    let item = &plan.items[0];
    append_entry(lib, |_| {
        Ok(EntryRecord {
            seq: 0,
            op_id: op_id.into(),
            kind: "move".into(),
            phase: "intent".into(),
            item_id: item.item_id.clone(),
            path_scope: "library".into(),
            src: Some(item.source.as_str().into()),
            dst: Some(item.destination.as_str().into()),
            hash: Some(item.content_hash.clone()),
            status: None,
            error: None,
            ts: "2026-12-31T00:00:00Z".into(),
            checksum: String::new(),
        })
    })
    .unwrap();
}

#[test]
fn reconcile_settles_completed_move_without_deleting_anything() {
    let (root, lib) = fixture("moved");
    let mut plan = load_stored_plan(&lib, &create_plan_id(&lib)).unwrap();
    let op_id = "op-test-moved";
    begin(&lib, &mut plan, op_id);
    intent(&lib, op_id, &plan);
    let item = &plan.items[0];
    let dst = lib.to_absolute(&item.destination);
    fs::create_dir_all(dst.parent().unwrap()).unwrap();
    fs::rename(lib.to_absolute(&item.source), dst).unwrap();
    drop(lib);

    let reopened = Library::open_for_write(&root).unwrap();
    let plan = load_stored_plan(&reopened, &plan.plan_id).unwrap();
    assert_eq!(plan.status, PlanStatus::Applied);
    assert!(reopened.to_absolute(&item.destination).is_file());
    assert!(!reopened.to_absolute(&item.source).exists());
    assert_eq!(reopened.read_revision().unwrap(), 1);
    let ops = read_operations(&reopened).unwrap();
    assert!(ops.iter().any(|r| r.record == "finish" && r.op_id == op_id));

    let (original, undo_plan) = prepare_undo(&reopened, Some(op_id)).unwrap();
    assert_eq!(original, op_id);
    assert_eq!(undo_plan.items.len(), 1);
    let report = apply_plan(&reopened, &undo_plan.plan_id).unwrap();
    assert_eq!(report.moved, 1);
    assert_eq!(report.failed, 0);
    assert!(reopened.to_absolute(&item.source).is_file());
    assert!(!reopened.to_absolute(&item.destination).exists());
    let latest = read_operations(&reopened)
        .unwrap()
        .into_iter()
        .rfind(|r| r.op_id == op_id)
        .unwrap();
    assert_eq!(latest.state, "undone");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reconcile_keeps_source_when_intent_was_written_before_move() {
    let (root, lib) = fixture("intent");
    let mut plan = load_stored_plan(&lib, &create_plan_id(&lib)).unwrap();
    let op_id = "op-test-intent";
    begin(&lib, &mut plan, op_id);
    intent(&lib, op_id, &plan);
    let item = &plan.items[0];
    drop(lib);

    let reopened = Library::open_for_write(&root).unwrap();
    assert!(reopened.to_absolute(&item.source).is_file());
    assert!(!reopened.to_absolute(&item.destination).exists());
    assert_eq!(
        read_operations(&reopened)
            .unwrap()
            .iter()
            .filter(|r| r.record == "finish")
            .count(),
        1
    );
    assert_eq!(
        load_stored_plan(&reopened, &plan.plan_id).unwrap().status,
        PlanStatus::Failed
    );
    assert_eq!(reopened.read_revision().unwrap(), 0);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reconcile_cleans_sift_temps_without_touching_user_files() {
    let (root, lib) = fixture("temps");
    drop(lib);
    fs::create_dir_all(root.join("Sift/Dates/tmp")).unwrap();
    fs::write(root.join("Sift/Dates/tmp/.sift-tmp-11-0"), b"partial").unwrap();
    fs::write(root.join("Sift/.sift/.sift-tmp-11-0"), b"stale").unwrap();
    fs::write(root.join("Pictures/.sift-tmp-user"), b"user").unwrap();

    let reopened = Library::open_for_write(&root).unwrap();
    assert!(!root.join("Sift/Dates/tmp/.sift-tmp-11-0").exists());
    assert!(!root.join("Sift/.sift/.sift-tmp-11-0").exists());
    assert_eq!(
        fs::read(root.join("Pictures/.sift-tmp-user")).unwrap(),
        b"user"
    );
    drop(reopened);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reconcile_keeps_both_files_when_source_and_destination_both_match() {
    let (root, lib) = fixture("both");
    let mut plan = load_stored_plan(&lib, &create_plan_id(&lib)).unwrap();
    let op_id = "op-test-both";
    begin(&lib, &mut plan, op_id);
    intent(&lib, op_id, &plan);
    let item = &plan.items[0];
    let dst = lib.to_absolute(&item.destination);
    fs::create_dir_all(dst.parent().unwrap()).unwrap();
    fs::copy(lib.to_absolute(&item.source), &dst).unwrap();
    drop(lib);

    let reopened = Library::open_for_write(&root).unwrap();
    assert!(reopened.to_absolute(&item.source).is_file());
    assert!(reopened.to_absolute(&item.destination).is_file());
    assert_eq!(reopened.read_revision().unwrap(), 0);
    assert_eq!(
        load_stored_plan(&reopened, &plan.plan_id).unwrap().status,
        PlanStatus::Failed
    );
    drop(reopened);
    fs::remove_dir_all(root).unwrap();
}

fn create_plan_id(lib: &Library) -> String {
    let dir = lib.plans_dir();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) == Some("json") {
            return path.file_stem().unwrap().to_string_lossy().into_owned();
        }
    }
    panic!("no plan");
}
