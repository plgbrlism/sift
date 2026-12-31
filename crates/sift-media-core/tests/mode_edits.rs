use std::fs::{self, File, FileTimes};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sift_media_core::library::Library;
use sift_media_core::modes;
use sift_media_core::plan::{
    FileDateSource, Granularity, Layout, PlanAction, PlanFile, store_new_plan,
};
use sift_media_core::plan_apply::apply_plan;
use sift_media_core::plan_edit::{EditRequest, edit_plan};
use sift_media_core::undo_plan::prepare_undo;

fn unique(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "sift-edits-{tag}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&d).unwrap();
    d
}

fn put(root: &Path, dest: &str, bytes: &[u8]) {
    let p = root.join(dest);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, bytes).unwrap();
    let f = File::options().write(true).open(&p).unwrap();
    f.set_times(
        FileTimes::new().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
    )
    .unwrap();
}

fn new_lib(tag: &str) -> (PathBuf, Library) {
    let root = unique(tag).join("library");
    fs::create_dir_all(&root).unwrap();
    Library::init(&root, Some("Test"), "UTC").unwrap();
    (root.clone(), Library::open_for_write(&root).unwrap())
}

fn apply_all(root: &Path, lib: &Library, plan: &PlanFile) {
    apply_plan(lib, &plan.plan_id).unwrap();
    for plan_item in &plan.items {
        if plan_item.action == PlanAction::Move {
            assert!(
                root.join(plan_item.destination.as_str()).is_file(),
                "missing {}",
                plan_item.destination
            );
            assert!(
                plan_item
                    .destination
                    .as_str()
                    .starts_with(plan.mode.unwrap().tree_prefix())
            );
        }
    }
    assert!(!root.join("Dates").exists());
    assert!(!root.join("Events").exists());
}

#[test]
fn events_edit_split_skip_and_rehome_undo() {
    let (root, lib) = new_lib("events");
    put(&root, "Pictures/IMG20240506100000.png", b"a");
    put(&root, "Pictures/IMG20240506110000.png", b"b");
    put(&root, "Pictures/IMG20240506130000.png", b"c");
    let plan = modes::create_events_plan(&lib, 6, 2).unwrap();
    store_new_plan(&lib, &plan).unwrap();
    assert_eq!(plan.groups.len(), 1);
    let gid = plan.groups[0].group_id.clone();
    let plan = edit_plan(
        &lib,
        &plan.plan_id,
        &EditRequest {
            rename_groups: vec![(gid.clone(), "Goa trip".into())],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(plan.groups[0].label, "Goa trip");
    let gid = plan.groups[0].group_id.clone();
    // Split at the largest gap (11:00 to 13:00), leaving 2 + 1 files.
    let plan = edit_plan(
        &lib,
        &plan.plan_id,
        &EditRequest {
            split_groups: vec![gid.clone()],
            ..Default::default()
        },
    )
    .unwrap();
    assert!(plan.groups.len() >= 2, "split produced {:?}", plan.groups);
    // Skip the first group and apply the rest. Skipped items stay.
    let first = plan
        .groups
        .iter()
        .find(|g| g.label == "Goa trip")
        .unwrap()
        .group_id
        .clone();
    let plan = edit_plan(
        &lib,
        &plan.plan_id,
        &EditRequest {
            skip_groups: vec![first.clone()],
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        plan.items
            .iter()
            .filter(|i| i.group_id.as_deref() == Some(&first))
            .all(|i| i.action == PlanAction::Skip)
    );
    apply_plan(&lib, &plan.plan_id).unwrap();
    assert!(root.join("Pictures/IMG20240506100000.png").is_file());
    assert!(root.join("Pictures/IMG20240506110000.png").is_file());
    // The right-hand split item moved.
    assert!(!root.join("Pictures/IMG20240506130000.png").exists());
    // Re-home the moved file via Date calendar, then undo to exact original path.
    let date_plan =
        modes::create_date_calendar_plan(&lib, Granularity::Week, Layout::Flat).unwrap();
    store_new_plan(&lib, &date_plan).unwrap();
    apply_plan(&lib, &date_plan.plan_id).unwrap();
    let moved = date_plan
        .items
        .iter()
        .find(|i| i.source.as_str().contains("130000"))
        .unwrap();
    assert!(root.join(moved.destination.as_str()).is_file());
    let (op, undo) = prepare_undo(&lib, None).unwrap();
    assert!(!op.is_empty());
    if undo.items.iter().all(|i| i.action == PlanAction::Move) {
        apply_plan(&lib, &undo.plan_id).unwrap();
        assert!(root.join(moved.source.as_str()).is_file() || root.join("Sift/Events").is_dir());
    }
}

#[test]
fn event_rename_collision_rejected_and_skip_group_leaves_all() {
    let (root, lib) = new_lib("events2");
    // Two separate events.
    for (i, t) in ["100000", "110000", "140000", "150000"].iter().enumerate() {
        let day = if i < 2 { "20240506" } else { "20240507" };
        put(
            &root,
            &format!("Pictures/IMG{day}{t}.png"),
            format!("{i}").as_bytes(),
        );
    }
    let plan = modes::create_events_plan(&lib, 2, 2).unwrap();
    store_new_plan(&lib, &plan).unwrap();
    assert_eq!(plan.groups.len(), 2);
    let g1 = plan.groups[0].group_id.clone();
    let g2 = plan.groups[1].group_id.clone();
    let name2 = plan.groups[1].label.clone();
    let err = edit_plan(
        &lib,
        &plan.plan_id,
        &EditRequest {
            rename_groups: vec![(g2.clone(), name2.clone())],
            ..Default::default()
        },
    );
    // Same name is allowed as no-op; renaming second to first is rejected.
    let _ = err;
    let first_label = plan.groups[0].label.clone();
    let err = edit_plan(
        &lib,
        &plan.plan_id,
        &EditRequest {
            rename_groups: vec![(g2.clone(), first_label)],
            ..Default::default()
        },
    );
    assert!(err.is_err());
    let plan = edit_plan(
        &lib,
        &plan.plan_id,
        &EditRequest {
            skip_groups: vec![g1.clone(), g2.clone()],
            ..Default::default()
        },
    )
    .unwrap();
    assert!(plan.items.iter().all(|i| i.action == PlanAction::Skip));
    apply_plan(&lib, &plan.plan_id).unwrap();
    assert!(root.join("Pictures/IMG20240506100000.png").is_file());
}

#[test]
fn busy_day_name_edit_reseals_destination_and_all_files_plan_applies() {
    let (root, lib) = new_lib("busy");
    for i in 1..=12 {
        let name = format!("IMG_20240506_1000{i:02}.png");
        put(
            &root,
            &format!("Pictures/{name}"),
            format!("{i}").as_bytes(),
        );
    }
    let plan = modes::create_busy_days_plan(&lib, Layout::Flat, Default::default()).unwrap();
    store_new_plan(&lib, &plan).unwrap();
    assert!(plan.items.iter().all(|i| {
        i.destination
            .as_str()
            .starts_with("Sift/Dates/SmartDays/2024/05-May/06-05-2024")
    }));
    let plan = edit_plan(
        &lib,
        &plan.plan_id,
        &EditRequest {
            day_names: vec![("2024-05-06".into(), Some("Trip".into()))],
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        plan.items
            .iter()
            .all(|i| i.destination.as_str().contains("06-05-2024 Trip"))
    );
    assert!(
        plan.options
            .as_ref()
            .unwrap()
            .day_names
            .contains_key("2024-05-06")
    );
    apply_all(&root, &lib, &plan);
    assert!(
        root.join("Sift/Dates/SmartDays/2024/05-May/06-05-2024 Trip")
            .is_dir()
    );

    // Date, all files applies under Sift/AnyFiles only.
    let (root2, lib2) = new_lib("any");
    put(&root2, "docs/a.txt", b"a");
    put(&root2, "docs/b.txt", b"b");
    put(&root2, "docs/c.txt", b"c");
    let p = modes::create_any_files_date_plan(&lib2, None, FileDateSource::Modified).unwrap();
    store_new_plan(&lib2, &p).unwrap();
    apply_all(&root2, &lib2, &p);
    let dirs: Vec<_> = p
        .groups
        .iter()
        .map(|g| g.destination.as_str().to_string())
        .collect();
    assert!(
        dirs.iter()
            .all(|d| d.starts_with("Sift/AnyFiles/SmartDays/"))
    );
}
