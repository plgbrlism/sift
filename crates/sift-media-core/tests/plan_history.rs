use sift_media_core::date_plan::create_date_plan;
use sift_media_core::library::Library;
use sift_media_core::plan::{Granularity, Layout, PlanStatus, load_stored_plan, store_new_plan};
use sift_media_core::plan_apply::apply_plan_with_progress;
use sift_media_core::progress::{CancelToken, Progress};
use sift_media_core::undo_plan::{mark_operation_undone, prepare_undo};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("sift-{tag}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn stop_after_two_items_keeps_completed_moves_undoable() {
    let root = temp_dir("stop");
    let cache = temp_dir("stop-cache");
    Library::init(&root, Some("Stop"), "UTC").unwrap();
    for i in [1u32, 2, 3, 4, 5] {
        fs::write(
            root.join(format!("IMG_2024010{i}.jpg")),
            format!("photo-{i}"),
        )
        .unwrap();
    }
    let lib = Library::open_for_write(&root).unwrap();
    let plan = create_date_plan(&lib, Granularity::Month, Layout::Flat).unwrap();
    store_new_plan(&lib, &plan).unwrap();
    let cancel = CancelToken::new();
    let trigger = cancel.clone();
    let progress = Progress::events("test", &cache, cancel, move |event| {
        if event.done >= 2 {
            trigger.cancel();
        }
    });
    let report = apply_plan_with_progress(&lib, &plan.plan_id, &progress).unwrap();
    assert_eq!(report.state, "stopped", "report: {report:?}");
    assert_eq!(report.moved, 2);
    assert_eq!(
        load_stored_plan(&lib, &plan.plan_id).unwrap().status,
        PlanStatus::Stopped
    );
    let history = sift_media_core::history::list(&lib).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].state, "stopped");
    assert_eq!(history[0].counts.get("moved"), Some(&2));

    let (original, undo) = prepare_undo(&lib, Some(&report.operation_id)).unwrap();
    let undo_report = sift_media_core::plan_apply::apply_plan(&lib, &undo.plan_id).unwrap();
    assert_eq!(undo_report.moved, 2);
    mark_operation_undone(&lib, &original, &undo, true).unwrap();
    for i in [1u32, 2, 3, 4, 5] {
        assert!(root.join(format!("IMG_2024010{i}.jpg")).is_file());
    }
    let history = sift_media_core::history::list(&lib).unwrap();
    assert!(history.iter().any(|op| op.state == "undone"));
    assert!(
        history
            .iter()
            .any(|op| op.kind == "undo" && op.state == "applied")
    );
    fs::remove_dir_all(root).ok();
    fs::remove_dir_all(cache).ok();
}
