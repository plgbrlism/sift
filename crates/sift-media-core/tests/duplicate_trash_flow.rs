use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sift_media_core::duplicate::{
    create_clean_plan, create_dedup_plan, list_review_groups, update_review_decisions,
};
use sift_media_core::journal::read_operations;
use sift_media_core::library::Library;
use sift_media_core::paths::RelPath;
use sift_media_core::plan::{
    DedupFileRef, DedupGroup, DedupPlanBody, DedupThresholds, PlanFile, PlanStatus,
    load_stored_plan, store_new_plan,
};
use sift_media_core::plan_apply::apply_plan;
use sift_media_core::portable_trash::{self, TrashState};
use sift_media_core::review::DecisionState;
use sift_media_core::trash_flow::{create_restore_plan, empty_trash, preview_empty_trash};
use sift_media_core::undo_plan::{mark_operation_undone, prepare_undo};

fn tmp(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "sift-b-core-trash-{tag}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(root.join("Pictures")).unwrap();
    root
}

fn setup_exact(tag: &str) -> (PathBuf, Library, PathBuf) {
    let root = tmp(tag);
    fs::write(root.join("Pictures/a.jpg"), b"same-photo-bytes").unwrap();
    fs::write(root.join("Pictures/b.jpg"), b"same-photo-bytes").unwrap();
    Library::init(&root, None, "UTC").unwrap();
    let cache = root.join("cache");
    let lib = Library::open_for_write(&root).unwrap();
    (root, lib, cache)
}

fn clean_one(lib: &Library, cache: &Path) -> (PlanFile, PlanFile, String) {
    let dedup = create_dedup_plan(lib, cache, &["exact".to_string()]).unwrap();
    assert_eq!(dedup.kind, sift_media_core::plan::PlanKind::Dedup);
    let clean = create_clean_plan(lib, &dedup.plan_id).unwrap();
    let report = apply_plan(lib, &clean.plan_id).unwrap();
    (dedup, clean, report.operation_id)
}

fn mtime_ns(path: &Path) -> i64 {
    fs::metadata(path)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
        .min(i64::MAX as u128) as i64
}

fn ref_for(root: &Path, rel: &str) -> DedupFileRef {
    let path = root.join(rel);
    let meta = fs::metadata(&path).unwrap();
    let hash = format!(
        "blake3:{}",
        sift_media_core::scan::hash_file(&path).unwrap()
    );
    DedupFileRef {
        path: RelPath::parse(rel).unwrap(),
        size: meta.len(),
        mtime_ns: mtime_ns(&path),
        hash,
    }
}

#[test]
fn exact_copy_moves_to_portable_trash_and_undo_restores() {
    let (root, lib, cache) = setup_exact("exact");
    let keeper_before = fs::read(root.join("Pictures/a.jpg")).unwrap();
    let copy_before = fs::read(root.join("Pictures/b.jpg")).unwrap();
    let (dedup, clean, op_id) = clean_one(&lib, &cache);
    let body = dedup.dedup.as_ref().unwrap();
    assert_eq!(body.groups.len(), 1);
    assert_eq!(body.groups[0].keeper.path.as_str(), "Pictures/a.jpg");
    assert_eq!(body.groups[0].copies[0].path.as_str(), "Pictures/b.jpg");
    let clean_body = clean.clean.as_ref().unwrap();
    assert_eq!(clean_body.items.len(), 1);
    let item = &clean_body.items[0];
    assert_eq!(item.source.as_str(), "Pictures/b.jpg");
    assert!(item.trash_path.as_str().starts_with("Sift/Trash/tr-"));
    assert!(!root.join("Pictures/b.jpg").exists());
    assert_eq!(
        fs::read(root.join("Pictures/a.jpg")).unwrap(),
        keeper_before
    );
    let trashed = lib.to_absolute(&item.trash_path);
    assert_eq!(fs::read(&trashed).unwrap(), copy_before);
    let sidecar = portable_trash::read_sidecar(&lib, &item.trash_id)
        .unwrap()
        .unwrap();
    assert_eq!(sidecar.state, TrashState::Trashed);
    assert_eq!(sidecar.source.as_str(), "Pictures/b.jpg");
    assert_eq!(sidecar.clean_plan_id, clean.plan_id);
    assert_eq!(sidecar.operation_id, op_id);
    let plan = load_stored_plan(&lib, &clean.plan_id).unwrap();
    assert_eq!(plan.status, PlanStatus::Applied);

    let (undo_of, undo_plan) = prepare_undo(&lib, Some(&op_id)).unwrap();
    assert_eq!(undo_of, op_id);
    let report = apply_plan(&lib, &undo_plan.plan_id).unwrap();
    assert_eq!(report.failed, 0);
    assert_eq!(report.moved, 1);
    assert_eq!(fs::read(root.join("Pictures/b.jpg")).unwrap(), copy_before);
    assert_eq!(
        fs::read(root.join("Pictures/a.jpg")).unwrap(),
        keeper_before
    );
    assert!(!trashed.exists());
    let sidecar = portable_trash::read_sidecar(&lib, &item.trash_id)
        .unwrap()
        .unwrap();
    assert_eq!(sidecar.state, TrashState::Restored);
    mark_operation_undone(&lib, &op_id, &undo_plan, true).unwrap();
    let latest = read_operations(&lib)
        .unwrap()
        .into_iter()
        .rfind(|r| r.op_id == op_id)
        .unwrap();
    assert_eq!(latest.state, "undone");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn review_change_stales_clean_plan_and_keeper_is_protected() {
    let root = tmp("keeper");
    fs::write(root.join("Pictures/a.jpg"), b"same").unwrap();
    fs::write(root.join("Pictures/b.jpg"), b"same").unwrap();
    fs::write(root.join("Pictures/c.jpg"), b"different").unwrap();
    Library::init(&root, None, "UTC").unwrap();
    let lib = Library::open_for_write(&root).unwrap();
    let a = ref_for(&root, "Pictures/a.jpg");
    let b = ref_for(&root, "Pictures/b.jpg");
    let c = ref_for(&root, "Pictures/c.jpg");
    let exact = DedupGroup {
        group_id: "g-exact".into(),
        kind: "exact".into(),
        hash: a.hash.clone(),
        keeper: a.clone(),
        copies: vec![b.clone()],
        review_only: false,
    };
    let similar = DedupGroup {
        group_id: "g-similar".into(),
        kind: "similar".into(),
        hash: b.hash.clone(),
        keeper: b.clone(),
        copies: vec![c.clone()],
        review_only: true,
    };
    let body = DedupPlanBody {
        policy_version: 1,
        algorithm_version: 2,
        kinds: vec!["exact".into(), "similar".into()],
        scan_roots: vec![".".into()],
        thresholds: DedupThresholds::default(),
        files_in_groups: 4,
        copies: 1,
        bytes_reclaimable: b.size,
        groups: vec![exact, similar],
    };
    let dedup = PlanFile::new_dedup(&lib.meta().library_id, 0, body, vec![]).unwrap();
    store_new_plan(&lib, &dedup).unwrap();
    let views = list_review_groups(&lib, &dedup.plan_id).unwrap();
    let protected = views[0]
        .copies
        .iter()
        .find(|c| c.path.as_str() == "Pictures/b.jpg")
        .unwrap();
    assert!(protected.protected_keeper);
    assert_eq!(protected.effective, DecisionState::Keep);
    let b_path = RelPath::parse("Pictures/b.jpg").unwrap();
    assert!(
        update_review_decisions(
            &lib,
            &dedup.plan_id,
            &[(b_path.clone(), DecisionState::Remove)]
        )
        .is_err()
    );
    let c_path = RelPath::parse("Pictures/c.jpg").unwrap();
    update_review_decisions(
        &lib,
        &dedup.plan_id,
        &[(c_path.clone(), DecisionState::Remove)],
    )
    .unwrap();
    let clean = create_clean_plan(&lib, &dedup.plan_id).unwrap();
    let items = &clean.clean.as_ref().unwrap().items;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].source.as_str(), "Pictures/c.jpg");
    assert!(items.iter().all(|i| i.source.as_str() != "Pictures/b.jpg"));
    assert_eq!(fs::read(root.join("Pictures/b.jpg")).unwrap(), b"same");
    assert_eq!(fs::read(root.join("Pictures/a.jpg")).unwrap(), b"same");
    // Review change after clean plan invalidates it before any move.
    update_review_decisions(&lib, &dedup.plan_id, &[(c_path, DecisionState::Keep)]).unwrap();
    let err = apply_plan(&lib, &clean.plan_id).unwrap_err();
    assert!(format!("{err:#}").contains("stale") || format!("{err:#}").contains("review"));
    assert_eq!(fs::read(root.join("Pictures/c.jpg")).unwrap(), b"different");
    assert!(portable_trash::list_sidecars(&lib).unwrap().is_empty());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn near_duplicate_undecided_stays_and_explicit_remove_moves() {
    let root = tmp("near");
    let pattern = |w: u32, h: u32| {
        image::RgbaImage::from_fn(w, h, |x, y| {
            let nx = x * 255 / (w - 1);
            let ny = y * 255 / (h - 1);
            let checker = ((x * 8 / w) + (y * 8 / h)) % 2 == 0;
            let base = if checker { 170 } else { 70 };
            image::Rgba([
                (base + nx / 5) as u8,
                (base + ny / 7) as u8,
                (255 - ny / 3) as u8,
                255,
            ])
        })
    };
    pattern(64, 64).save(root.join("Pictures/a.png")).unwrap();
    pattern(48, 48).save(root.join("Pictures/b.png")).unwrap();
    Library::init(&root, None, "UTC").unwrap();
    let cache = root.join("cache");
    let lib = Library::open_for_write(&root).unwrap();
    let dedup = create_dedup_plan(&lib, &cache, &["similar".to_string()]).unwrap();
    let groups = dedup.dedup.as_ref().unwrap().groups.clone();
    assert!(!groups.is_empty());
    let clean = create_clean_plan(&lib, &dedup.plan_id).unwrap();
    assert!(clean.clean.as_ref().unwrap().items.is_empty());
    let copy = groups[0].copies[0].path.clone();
    update_review_decisions(
        &lib,
        &dedup.plan_id,
        &[(copy.clone(), DecisionState::Remove)],
    )
    .unwrap();
    let clean = create_clean_plan(&lib, &dedup.plan_id).unwrap();
    assert_eq!(clean.clean.as_ref().unwrap().items.len(), 1);
    assert_eq!(clean.clean.as_ref().unwrap().items[0].source, copy);
    let report = apply_plan(&lib, &clean.plan_id).unwrap();
    assert_eq!(report.failed, 0);
    assert_eq!(report.moved, 1);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn empty_trash_requires_confirmation_and_ignores_unrecorded_files() {
    let (root, lib, cache) = setup_exact("empty");
    let (_dedup, _clean, op_id) = clean_one(&lib, &cache);
    let item = portable_trash::list_sidecars(&lib).unwrap()[0].clone();
    let unrecorded = root.join("Sift/Trash/unrecorded.txt");
    fs::write(&unrecorded, b"keep-me").unwrap();
    let preview = preview_empty_trash(&lib, None).unwrap();
    assert_eq!(preview.items, 1);
    assert_eq!(preview.bytes, b"same-photo-bytes".len() as u64);
    assert!(empty_trash(&lib, None, false).is_err());
    assert!(
        portable_trash::read_sidecar(&lib, &item.trash_id)
            .unwrap()
            .is_some()
    );
    let report = empty_trash(&lib, None, true).unwrap();
    assert_eq!(report.deleted, 1);
    assert!(
        portable_trash::read_sidecar(&lib, &item.trash_id)
            .unwrap()
            .is_none()
    );
    assert!(!lib.to_absolute(&item.trash_path).exists());
    assert_eq!(fs::read(&unrecorded).unwrap(), b"keep-me");
    let empty_op = report.operation_id;
    let err = prepare_undo(&lib, Some(&empty_op)).unwrap_err();
    assert!(format!("{err:#}").contains("cannot be undone"));
    let err = prepare_undo(&lib, Some(&op_id)).unwrap_err();
    assert!(format!("{err:#}").contains("blocked") || format!("{err:#}").contains("no "));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn trash_index_rebuilds_from_authoritative_sidecars_and_same_names_are_distinct() {
    let root = tmp("index");
    fs::create_dir_all(root.join("Pictures/one")).unwrap();
    fs::create_dir_all(root.join("Pictures/two")).unwrap();
    fs::write(root.join("Pictures/one/a.jpg"), b"duplicate").unwrap();
    fs::write(root.join("Pictures/two/a.jpg"), b"duplicate").unwrap();
    Library::init(&root, None, "UTC").unwrap();
    let cache = root.join("cache");
    let lib = Library::open_for_write(&root).unwrap();
    let dedup = create_dedup_plan(&lib, &cache, &["exact".to_string()]).unwrap();
    let clean = create_clean_plan(&lib, &dedup.plan_id).unwrap();
    apply_plan(&lib, &clean.plan_id).unwrap();
    let sidecars = portable_trash::list_sidecars(&lib).unwrap();
    assert_eq!(sidecars.len(), 1);
    let index_path = lib.state_dir().join("trash-index.json");
    fs::write(&index_path, b"broken").unwrap();
    let index = portable_trash::rebuild_index(&lib).unwrap();
    assert_eq!(index.count, 1);
    assert_eq!(index.bytes, b"duplicate".len() as u64);
    let parsed: serde_json::Value =
        serde_json::from_slice(&fs::read(&index_path).unwrap()).unwrap();
    assert_eq!(parsed["count"], 1);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn individual_trash_restore_is_a_separate_operation() {
    let (root, lib, cache) = setup_exact("restore-item");
    let (_dedup, clean, clean_op) = clean_one(&lib, &cache);
    let item = clean.clean.as_ref().unwrap().items[0].clone();
    let plan = create_restore_plan(&lib, std::slice::from_ref(&item.trash_id)).unwrap();
    let report = apply_plan(&lib, &plan.plan_id).unwrap();
    assert_eq!(report.failed, 0);
    assert_eq!(report.moved, 1);
    assert_eq!(
        fs::read(root.join("Pictures/b.jpg")).unwrap(),
        b"same-photo-bytes"
    );
    let clean_latest = read_operations(&lib)
        .unwrap()
        .into_iter()
        .rfind(|r| r.op_id == clean_op)
        .unwrap();
    assert_eq!(clean_latest.state, "applied");
    assert_eq!(
        portable_trash::read_sidecar(&lib, &item.trash_id)
            .unwrap()
            .unwrap()
            .state,
        TrashState::Restored
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn keeper_change_before_clean_refuses_with_no_trash_changes() {
    let (root, lib, cache) = setup_exact("keeper-change");
    let dedup = create_dedup_plan(&lib, &cache, &["exact".to_string()]).unwrap();
    fs::write(root.join("Pictures/a.jpg"), b"keeper-changed!").unwrap();
    let err = create_clean_plan(&lib, &dedup.plan_id).unwrap_err();
    assert!(format!("{err:#}").contains("changed"));
    assert!(root.join("Pictures/b.jpg").is_file());
    assert!(portable_trash::list_sidecars(&lib).unwrap().is_empty());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn copy_change_after_clean_plan_refuses_before_any_move() {
    let (root, lib, cache) = setup_exact("copy-change");
    let dedup = create_dedup_plan(&lib, &cache, &["exact".to_string()]).unwrap();
    let clean = create_clean_plan(&lib, &dedup.plan_id).unwrap();
    fs::write(root.join("Pictures/b.jpg"), b"copy-changed!!").unwrap();
    let err = apply_plan(&lib, &clean.plan_id).unwrap_err();
    assert!(format!("{err:#}").contains("changed"));
    assert!(root.join("Pictures/b.jpg").is_file());
    assert!(portable_trash::list_sidecars(&lib).unwrap().is_empty());
    assert_eq!(
        fs::read(root.join("Pictures/a.jpg")).unwrap(),
        b"same-photo-bytes"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn clean_plan_that_names_keeper_is_rejected_by_schema() {
    let (root, lib, cache) = setup_exact("forged");
    let dedup = create_dedup_plan(&lib, &cache, &["exact".to_string()]).unwrap();
    let clean = create_clean_plan(&lib, &dedup.plan_id).unwrap();
    let mut body = clean.clean.clone().unwrap();
    body.items[0].source = body.keepers[0].clone();
    let err = PlanFile::new_clean(
        &lib.meta().library_id,
        lib.read_revision().unwrap(),
        body,
        vec![],
    )
    .unwrap_err();
    assert!(format!("{err:#}").contains("keeper"));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn same_basename_copies_get_distinct_trash_paths() {
    let root = tmp("basenames");
    fs::create_dir_all(root.join("Pictures/0")).unwrap();
    fs::create_dir_all(root.join("Pictures/one")).unwrap();
    fs::create_dir_all(root.join("Pictures/two")).unwrap();
    for p in [
        "Pictures/0/a.jpg",
        "Pictures/one/a.jpg",
        "Pictures/two/a.jpg",
    ] {
        fs::write(root.join(p), b"three-identical").unwrap();
    }
    Library::init(&root, None, "UTC").unwrap();
    let cache = root.join("cache");
    let lib = Library::open_for_write(&root).unwrap();
    let dedup = create_dedup_plan(&lib, &cache, &["exact".to_string()]).unwrap();
    let clean = create_clean_plan(&lib, &dedup.plan_id).unwrap();
    let items = &clean.clean.as_ref().unwrap().items;
    assert_eq!(items.len(), 2);
    assert_ne!(items[0].trash_path, items[1].trash_path);
    assert_eq!(items[0].trash_path.file_name(), "a.jpg");
    assert_eq!(items[1].trash_path.file_name(), "a.jpg");
    assert_ne!(items[0].trash_id, items[1].trash_id);
    let report = apply_plan(&lib, &clean.plan_id).unwrap();
    assert_eq!(report.moved, 2);
    assert_eq!(portable_trash::list_sidecars(&lib).unwrap().len(), 2);
    assert_eq!(
        fs::read(root.join("Pictures/0/a.jpg")).unwrap(),
        b"three-identical"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn copied_library_trash_undo_uses_new_mount_path_and_no_absolute_paths() {
    let (root, lib, cache) = setup_exact("copied");
    let (dedup, clean, op_id) = clean_one(&lib, &cache);
    let root_text = root.display().to_string();
    for id in [&dedup.plan_id, &clean.plan_id] {
        let file = lib.plan_path(id).unwrap();
        let text = fs::read_to_string(file).unwrap();
        assert!(!text.contains(&root_text), "plan leaked mount path");
    }
    let sidecar_text = fs::read_to_string(
        portable_trash::sidecar_path(&lib, &clean.clean.as_ref().unwrap().items[0].trash_id)
            .unwrap(),
    )
    .unwrap();
    assert!(
        !sidecar_text.contains(&root_text),
        "sidecar leaked mount path"
    );
    drop(lib);
    let moved = root.with_file_name(format!(
        "{}-moved",
        root.file_name().unwrap().to_string_lossy()
    ));
    copy_dir_all(&root, &moved);
    let reopened = Library::open_for_write(&moved).unwrap();
    let (_original, undo_plan) = prepare_undo(&reopened, Some(&op_id)).unwrap();
    let report = apply_plan(&reopened, &undo_plan.plan_id).unwrap();
    assert_eq!(report.failed, 0);
    assert_eq!(
        fs::read(moved.join("Pictures/b.jpg")).unwrap(),
        b"same-photo-bytes"
    );
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&moved);
}

fn copy_dir_all(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let target = dst.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir_all(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn occupied_original_blocks_undo_until_cleared() {
    let (root, lib, cache) = setup_exact("occupied");
    let (_dedup, clean, op_id) = clean_one(&lib, &cache);
    let item = clean.clean.as_ref().unwrap().items[0].clone();
    fs::write(root.join("Pictures/b.jpg"), b"new-file").unwrap();
    let (_original, undo_plan) = prepare_undo(&lib, Some(&op_id)).unwrap();
    assert_eq!(
        undo_plan.restore.as_ref().unwrap().items[0].action,
        sift_media_core::plan::PlanAction::Blocked
    );
    let err = apply_plan(&lib, &undo_plan.plan_id).unwrap_err();
    assert!(format!("{err:#}").contains("blocked"));
    assert_eq!(fs::read(root.join("Pictures/b.jpg")).unwrap(), b"new-file");
    assert!(lib.to_absolute(&item.trash_path).is_file());
    fs::remove_file(root.join("Pictures/b.jpg")).unwrap();
    let (_original, retry) = prepare_undo(&lib, Some(&op_id)).unwrap();
    let report = apply_plan(&lib, &retry.plan_id).unwrap();
    assert_eq!(report.failed, 0);
    assert_eq!(
        fs::read(root.join("Pictures/b.jpg")).unwrap(),
        b"same-photo-bytes"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn case_only_restore_collision_is_refused() {
    let (root, lib, cache) = setup_exact("case");
    let (_dedup, _clean, op_id) = clean_one(&lib, &cache);
    fs::write(root.join("Pictures/B.JPG"), b"case-occupant").unwrap();
    let (_original, undo_plan) = prepare_undo(&lib, Some(&op_id)).unwrap();
    assert_eq!(
        undo_plan.restore.as_ref().unwrap().items[0].action,
        sift_media_core::plan::PlanAction::Blocked
    );
    assert!(apply_plan(&lib, &undo_plan.plan_id).is_err());
    assert_eq!(
        fs::read(root.join("Pictures/B.JPG")).unwrap(),
        b"case-occupant"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn no_legacy_os_trash_record_is_imported_or_emptied() {
    let (root, lib, _cache) = setup_exact("legacy");
    let legacy_dir = root.join("legacy-os-state");
    fs::create_dir_all(&legacy_dir).unwrap();
    fs::write(legacy_dir.join("trash-record.json"), b"legacy").unwrap();
    let unrecorded = root.join("Sift/Trash/legacy-os-file.jpg");
    fs::create_dir_all(unrecorded.parent().unwrap()).unwrap();
    fs::write(&unrecorded, b"legacy-media").unwrap();
    assert!(preview_empty_trash(&lib, None).unwrap().items == 0);
    assert!(empty_trash(&lib, None, true).is_err());
    assert_eq!(fs::read(&unrecorded).unwrap(), b"legacy-media");
    assert_eq!(
        fs::read(legacy_dir.join("trash-record.json")).unwrap(),
        b"legacy"
    );
    assert!(portable_trash::list_sidecars(&lib).unwrap().is_empty());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn clean_undo_retry_restores_only_remaining_items() {
    let root = tmp("retry");
    fs::create_dir_all(root.join("Pictures/one")).unwrap();
    fs::create_dir_all(root.join("Pictures/two")).unwrap();
    fs::write(root.join("Pictures/a.jpg"), b"three-identical").unwrap();
    fs::write(root.join("Pictures/one/b.jpg"), b"three-identical").unwrap();
    fs::write(root.join("Pictures/two/c.jpg"), b"three-identical").unwrap();
    Library::init(&root, None, "UTC").unwrap();
    let cache = root.join("cache");
    let lib = Library::open_for_write(&root).unwrap();
    let dedup = create_dedup_plan(&lib, &cache, &["exact".to_string()]).unwrap();
    let clean = create_clean_plan(&lib, &dedup.plan_id).unwrap();
    let clean_op = apply_plan(&lib, &clean.plan_id).unwrap().operation_id;
    let items = clean.clean.as_ref().unwrap().items.clone();
    assert_eq!(items.len(), 2);
    // Restore one item through the separate trash restore path.
    let one = create_restore_plan(&lib, std::slice::from_ref(&items[0].trash_id)).unwrap();
    apply_plan(&lib, &one.plan_id).unwrap();
    assert!(root.join(items[0].source.as_str()).is_file());
    // Clean undo now restores only the other item and is not blocked by the separate restore.
    let (original, undo_plan) = prepare_undo(&lib, Some(&clean_op)).unwrap();
    assert_eq!(original, clean_op);
    assert_eq!(undo_plan.restore.as_ref().unwrap().items.len(), 1);
    assert_eq!(
        undo_plan.restore.as_ref().unwrap().items[0].original,
        items[1].source
    );
    let report = apply_plan(&lib, &undo_plan.plan_id).unwrap();
    assert_eq!(report.failed, 0);
    assert!(root.join(items[1].source.as_str()).is_file());
    assert_eq!(
        portable_trash::read_sidecar(&lib, &items[0].trash_id)
            .unwrap()
            .unwrap()
            .state,
        TrashState::Restored
    );
    assert_eq!(
        portable_trash::read_sidecar(&lib, &items[1].trash_id)
            .unwrap()
            .unwrap()
            .state,
        TrashState::Restored
    );
    let _ = fs::remove_dir_all(root);
}
