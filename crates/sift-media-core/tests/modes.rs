use std::fs::{self, File, FileTimes};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sift_media_core::library::Library;
use sift_media_core::modes;
use sift_media_core::plan::{FileDateSource, Granularity};

fn unique(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "sift-modes-{tag}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&d).unwrap();
    d
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/media")
        .join(name)
}

fn new_library(tag: &str) -> (PathBuf, Library) {
    let root = unique(tag).join("library");
    fs::create_dir_all(&root).unwrap();
    Library::init(&root, Some("Fixture"), "UTC").unwrap();
    let meta_path = root.join("Sift/.sift/library.json");
    let mut meta: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&meta_path).unwrap()).unwrap();
    meta["library_id"] = serde_json::Value::String("fixture-library".into());
    fs::write(
        &meta_path,
        serde_json::to_string_pretty(&meta).unwrap() + "\n",
    )
    .unwrap();
    (root.clone(), Library::open(&root).unwrap())
}

fn fixed_time() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000)
}

fn put(root: &Path, dest: &str, bytes: &[u8]) {
    let p = root.join(dest);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, bytes).unwrap();
    let f = File::options().write(true).open(&p).unwrap();
    f.set_times(FileTimes::new().set_modified(fixed_time()))
        .unwrap();
}

fn copy_fixture(root: &Path, dest: &str, fixture_name: &str) {
    let bytes = fs::read(fixture(fixture_name)).unwrap();
    put(root, dest, &bytes);
}

fn assert_golden(name: &str, plan: &PlanForTest) {
    let expected = include_str!("golden/modes/date-calendar.digest");
    let _ = expected;
    let path = format!(
        "{}/tests/golden/modes/{name}.digest",
        env!("CARGO_MANIFEST_DIR")
    );
    let expected = fs::read_to_string(&path).unwrap();
    assert_eq!(plan.digest, expected.trim(), "golden mismatch for {name}");
}

struct PlanForTest {
    digest: String,
}

fn digest_of(plan: sift_media_core::plan::PlanFile) -> PlanForTest {
    assert_eq!(plan.schema, "sift.plan");
    // Validate no root-level destinations.
    let prefix = plan.mode.unwrap().tree_prefix();
    for item in &plan.items {
        if matches!(
            item.action,
            sift_media_core::plan::PlanAction::Move
                | sift_media_core::plan::PlanAction::InPlace
                | sift_media_core::plan::PlanAction::Blocked
        ) {
            assert!(
                item.destination.as_str().starts_with(prefix),
                "{} missing {}",
                item.destination,
                prefix
            );
        }
    }
    PlanForTest {
        digest: plan.digest,
    }
}

#[test]
fn every_mode_matches_golden_digest() {
    // Date calendar
    let (root, lib) = new_library("date");
    copy_fixture(&root, "Pictures/a.jpg", "exif_date_camera.jpg");
    copy_fixture(&root, "Pictures/nodate.png", "plain.png");
    let p = modes::create_date_calendar_plan(
        &lib,
        Granularity::Week,
        sift_media_core::plan::Layout::Flat,
    )
    .unwrap();
    assert_golden("date-calendar", &digest_of(p));
    drop(lib);

    // Busy days
    let (root, lib) = new_library("busy");
    for i in 1..=3 {
        copy_fixture(
            &root,
            &format!("Pictures/IMG_20240506_10000{i}.png"),
            "plain.png",
        );
    }
    let p = modes::create_busy_days_plan(
        &lib,
        sift_media_core::plan::Layout::Flat,
        Default::default(),
    )
    .unwrap();
    assert_golden("date-smart-days", &digest_of(p));
    drop(lib);

    // Events
    let (root, lib) = new_library("events");
    copy_fixture(&root, "Pictures/IMG_20240506_100000.png", "plain.png");
    copy_fixture(&root, "Pictures/IMG_20240506_110000.png", "plain.png");
    copy_fixture(&root, "Pictures/IMG_20240507_100000.png", "plain.png");
    let p = modes::create_events_plan(&lib, 6, 2).unwrap();
    assert_golden("events", &digest_of(p));
    drop(lib);

    // Location
    let (root, lib) = new_library("location");
    copy_fixture(&root, "Pictures/gps.jpg", "exif_gps_bangalore.jpg");
    copy_fixture(&root, "Pictures/video.mp4", "video_camera_gps.mp4");
    copy_fixture(&root, "Pictures/zero.jpg", "exif_gps_zero.jpg");
    let p = modes::create_location_plan(&lib).unwrap();
    assert_golden("location", &digest_of(p));
    drop(lib);

    // Camera
    let (root, lib) = new_library("camera");
    copy_fixture(&root, "Pictures/a.jpg", "exif_date_camera.jpg");
    copy_fixture(&root, "Pictures/v.mp4", "video_camera_gps.mp4");
    copy_fixture(&root, "Pictures/v2.mp4", "video_out_of_range.mp4");
    copy_fixture(&root, "Pictures/none.png", "plain.png");
    let p = modes::create_camera_plan(&lib).unwrap();
    assert_golden("camera", &digest_of(p));
    drop(lib);

    // Type
    let (root, lib) = new_library("type");
    copy_fixture(&root, "Pictures/WhatsApp Image 2024.png", "plain.png");
    copy_fixture(&root, "Pictures/Screenshot_2024-05-06.png", "plain.png");
    copy_fixture(&root, "Pictures/plain.png", "plain.png");
    copy_fixture(&root, "Pictures/broken.png", "broken.png");
    copy_fixture(&root, "Pictures/v.mp4", "video_camera_gps.mp4");
    copy_fixture(&root, "Pictures/cam.jpg", "exif_date_camera.jpg");
    let p = modes::create_type_plan(&lib).unwrap();
    assert_golden("type", &digest_of(p));
    drop(lib);

    // Extension
    let (root, lib) = new_library("ext");
    put(&root, "files/archive.tar.gz", b"gz");
    put(&root, "files/PDF", b"pdf");
    put(&root, "files/photo.JPG", b"jpg");
    put(&root, "files/partial.part", b"partial");
    put(&root, "files/Thumbs.db", b"thumbs");
    put(&root, "dates.plan.json", b"{}");
    put(&root, "Sift/Dates/2024/old.jpg", b"old");
    let p = modes::create_extension_plan(&lib).unwrap();
    assert_eq!(p.items.len(), 4);
    assert_golden("extension", &digest_of(p));
    drop(lib);

    // Date all files
    let (root, lib) = new_library("any");
    put(&root, "docs/note.txt", b"hello");
    copy_fixture(&root, "docs/IMG_20240506_100000.png", "plain.png");
    let p =
        modes::create_any_files_date_plan(&lib, Some(Granularity::Week), FileDateSource::Modified)
            .unwrap();
    assert_golden("any-files-date", &digest_of(p));
    let p = modes::create_any_files_date_plan(&lib, None, FileDateSource::Modified).unwrap();
    assert_golden("any-files-date-smart-days", &digest_of(p));
    drop(lib);
}

#[test]
fn location_and_camera_modes_use_metadata() {
    let (root, lib) = new_library("meta");
    copy_fixture(&root, "Pictures/gps.jpg", "exif_gps_bangalore.jpg");
    copy_fixture(&root, "Pictures/cam.jpg", "exif_date_camera.jpg");
    copy_fixture(&root, "Pictures/v.mp4", "video_camera_gps.mp4");
    let loc = modes::create_location_plan(&lib).unwrap();
    assert!(
        loc.items
            .iter()
            .any(|i| i.action == sift_media_core::plan::PlanAction::Move
                && i.destination.as_str().starts_with("Sift/Locations/India/"))
    );
    let cam = modes::create_camera_plan(&lib).unwrap();
    let dirs: Vec<_> = cam
        .groups
        .iter()
        .map(|g| g.destination.as_str().to_string())
        .collect();
    assert!(
        dirs.iter().any(|d| d == "Sift/Cameras/Acme Cam 1"),
        "{dirs:?}"
    );
    assert!(
        dirs.iter().any(|d| d == "Sift/Cameras/Apple iPhone 12"),
        "{dirs:?}"
    );
    let ty = modes::create_type_plan(&lib).unwrap();
    assert!(ty.groups.iter().any(|g| g.label == "Videos"));
    assert!(ty.groups.iter().any(|g| g.label == "Camera Photos"));
}

#[test]
fn type_whatsapp_pattern_and_screenshot_readability() {
    let (root, lib) = new_library("types2");
    copy_fixture(&root, "Pictures/IMG-20240506-WA0001.jpg", "plain.png");
    copy_fixture(&root, "Pictures/a.png", "plain.png");
    copy_fixture(&root, "Pictures/b.png", "broken.png");
    copy_fixture(&root, "Pictures/random.txt", "plain.png");
    let p = modes::create_type_plan(&lib).unwrap();
    let labels: Vec<_> = p.groups.iter().map(|g| g.label.clone()).collect();
    assert!(labels.contains(&"WhatsApp".to_string()), "{labels:?}");
    assert!(labels.contains(&"Screenshots".to_string()), "{labels:?}");
    assert_no_root_mode_output(&p);
}

#[test]
fn all_file_modes_skip_legacy_truth_and_partial_files() {
    let (root, lib) = new_library("clean");
    put(&root, "dates.plan.json", b"{}");
    put(&root, "files/partial.part", b"x");
    put(&root, "files/Thumbs.db", b"x");
    put(&root, "files/.hidden", b"x");
    put(&root, "files/ok.txt", b"ok");
    let p = modes::create_extension_plan(&lib).unwrap();
    let sources: Vec<_> = p
        .items
        .iter()
        .map(|i| i.source.as_str().to_string())
        .collect();
    assert_eq!(sources, vec!["files/ok.txt"]);
    assert!(root.join("dates.plan.json").is_file());
    assert_no_root_mode_output(&p);
}

fn assert_no_root_mode_output(plan: &sift_media_core::plan::PlanFile) {
    let prefix = plan.mode.unwrap().tree_prefix();
    for item in &plan.items {
        if item.action != sift_media_core::plan::PlanAction::Skip
            && item.action != sift_media_core::plan::PlanAction::Exclude
        {
            assert!(
                item.destination.as_str().starts_with(prefix),
                "{}",
                item.destination
            );
        }
    }
    // Every planned destination has a managed Sift prefix, never a path at the library root.
    for item in &plan.items {
        assert!(
            item.destination.as_str().starts_with("Sift/")
                || item.action == sift_media_core::plan::PlanAction::Skip
        );
    }
}
