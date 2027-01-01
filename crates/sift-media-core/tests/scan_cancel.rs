use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use sift_media_core::error::{ErrorCode, error_code};
use sift_media_core::library::Library;
use sift_media_core::library_scan::scan_library_with_progress;
use sift_media_core::modes::create_plan_for_mode_name_with_progress;
use sift_media_core::plan::{FileDateSource, Granularity, Layout};
use sift_media_core::progress::{CancelToken, Progress};

fn unique(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "sift-cancel-{tag}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

#[test]
fn cancelled_scan_stops_before_walking_files() {
    let root = unique("scan");
    fs::create_dir_all(root.join("Pictures")).unwrap();
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/media");
    fs::copy(fixtures.join("plain.png"), root.join("Pictures/a.png")).unwrap();
    Library::init(&root, None, "UTC").unwrap();
    let lib = Library::open_for_write(&root).unwrap();
    let cache = root.join("cache");
    let cancel = CancelToken::new();
    let handler_cancel = cancel.clone();
    let progress = Progress::events("library.scan", &cache, cancel, move |_| {
        handler_cancel.cancel();
    });
    let err = scan_library_with_progress(&lib, &cache, Some(&progress)).unwrap_err();
    assert_eq!(error_code(&err), ErrorCode::Cancelled);
    assert!(
        !cache
            .join(&lib.meta().library_id)
            .join("catalog.sqlite")
            .exists()
    );
    drop(lib);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn cancelled_plan_creation_stops_while_collecting_sources() {
    let root = unique("plan");
    fs::create_dir_all(root.join("Pictures")).unwrap();
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/media");
    fs::copy(fixtures.join("plain.png"), root.join("Pictures/a.png")).unwrap();
    Library::init(&root, None, "UTC").unwrap();
    let lib = Library::open_for_write(&root).unwrap();
    let cache = root.join("cache");
    let cancel = CancelToken::new();
    let handler_cancel = cancel.clone();
    let progress = Progress::events("plan.create", &cache, cancel, move |_| {
        handler_cancel.cancel();
    });
    let err = create_plan_for_mode_name_with_progress(
        &lib,
        "date.calendar",
        Some(Granularity::Week),
        Layout::Flat,
        FileDateSource::Modified,
        Some(&progress),
    )
    .unwrap_err();
    assert_eq!(error_code(&err), ErrorCode::Cancelled);
    drop(lib);
    fs::remove_dir_all(&root).unwrap();
}
