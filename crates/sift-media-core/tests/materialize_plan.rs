#![cfg(feature = "semantic")]
use std::fs;
use std::path::PathBuf;

use sift_media_core::library::Library;
use sift_media_core::materialize::{MaterializeRequest, ViewKind, create_materialization_plan};
use sift_media_core::paths::RelPath;
use sift_media_core::plan::{PlanAction, store_new_plan};
use sift_media_core::plan_apply::apply_plan;
use sift_media_core::undo_plan::prepare_undo;

fn temp_library(tag: &str) -> (PathBuf, Library) {
    let root = std::env::temp_dir().join(format!(
        "sift-materialize-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(root.join("Pictures")).unwrap();
    fs::write(root.join("Pictures/a.jpg"), b"fake-jpeg-content").unwrap();
    Library::init(&root, None, "UTC").unwrap();
    let lib = Library::open(&root).unwrap();
    (root, lib)
}

fn request(kind: ViewKind, copy: bool) -> MaterializeRequest {
    MaterializeRequest {
        kind,
        view_id: match kind {
            ViewKind::Tags => "tag-cat".into(),
            ViewKind::Groups => "cluster-abc".into(),
        },
        label: "cat".into(),
        model_id: "RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX".into(),
        model_revision: "rev-1".into(),
        recipe_id: "rust-image-v1".into(),
        taxonomy_hash: match kind {
            ViewKind::Tags => Some("tax-hash".into()),
            ViewKind::Groups => None,
        },
        sources: vec![RelPath::parse("Pictures/a.jpg").unwrap()],
        copy,
    }
}

#[test]
fn materialize_copy_and_undo_remove_only_created_copy() {
    let (root, lib) = temp_library("copy");
    let plan = create_materialization_plan(&lib, &request(ViewKind::Tags, true)).unwrap();
    assert_eq!(plan.materialize.as_ref().unwrap().total_bytes, 17);
    assert_eq!(plan.items[0].action, PlanAction::Copy);
    store_new_plan(&lib, &plan).unwrap();
    let before = lib.read_revision().unwrap();
    let applied = apply_plan(&lib, &plan.plan_id).unwrap();
    assert_eq!(applied.copied, 1);
    assert_eq!(applied.state, "applied");
    let created = root.join("Sift/Tags/cat/Pictures/a.jpg");
    assert!(created.is_file());
    assert!(root.join("Pictures/a.jpg").is_file());
    assert_eq!(fs::read(&created).unwrap(), b"fake-jpeg-content");
    assert_eq!(lib.read_revision().unwrap(), before + 1);

    let (_, undo) = prepare_undo(&lib, Some(&applied.operation_id)).unwrap();
    assert_eq!(undo.items[0].action, PlanAction::RemoveCopy);
    let undone = apply_plan(&lib, &undo.plan_id).unwrap();
    assert_eq!(undone.removed, 1);
    assert!(!created.exists());
    assert!(root.join("Pictures/a.jpg").is_file());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn materialize_link_undo_keeps_source() {
    let (root, lib) = temp_library("link");
    let plan = create_materialization_plan(&lib, &request(ViewKind::Groups, false)).unwrap();
    assert_eq!(plan.items[0].action, PlanAction::Link);
    store_new_plan(&lib, &plan).unwrap();
    let applied = apply_plan(&lib, &plan.plan_id).unwrap();
    assert_eq!(applied.linked, 1);
    let created = root.join("Sift/Groups/cluster-abc/Pictures/a.jpg");
    assert!(created.is_file());
    let (_, undo) = prepare_undo(&lib, Some(&applied.operation_id)).unwrap();
    assert_eq!(undo.items[0].action, PlanAction::RemoveLink);
    apply_plan(&lib, &undo.plan_id).unwrap();
    assert!(!created.exists());
    assert!(root.join("Pictures/a.jpg").is_file());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn changed_copy_is_not_removed_by_undo() {
    let (root, lib) = temp_library("tamper");
    let plan = create_materialization_plan(&lib, &request(ViewKind::Tags, true)).unwrap();
    store_new_plan(&lib, &plan).unwrap();
    let applied = apply_plan(&lib, &plan.plan_id).unwrap();
    let created = root.join("Sift/Tags/cat/Pictures/a.jpg");
    fs::write(&created, b"user-edited-copy").unwrap();
    let (_, undo) = prepare_undo(&lib, Some(&applied.operation_id)).unwrap();
    assert_eq!(undo.items[0].action, PlanAction::Blocked);
    assert!(apply_plan(&lib, &undo.plan_id).is_err());
    assert_eq!(fs::read(&created).unwrap(), b"user-edited-copy");
    assert!(root.join("Pictures/a.jpg").is_file());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn occupied_destination_blocks_materialization_before_any_copy() {
    let (root, lib) = temp_library("occupied");
    let occupied = root.join("Sift/Tags/cat/Pictures/a.jpg");
    fs::create_dir_all(occupied.parent().unwrap()).unwrap();
    fs::write(&occupied, b"existing").unwrap();
    let plan = create_materialization_plan(&lib, &request(ViewKind::Tags, true)).unwrap();
    assert_eq!(plan.items[0].action, PlanAction::Blocked);
    store_new_plan(&lib, &plan).unwrap();
    assert!(apply_plan(&lib, &plan.plan_id).is_err());
    assert_eq!(fs::read(&occupied).unwrap(), b"existing");
    let _ = fs::remove_dir_all(root);
}
