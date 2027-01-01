use rusqlite::Connection;
use sift_media_core::library::Library;
use sift_media_core::library_scan::scan_library;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "sift-date-cache-{tag}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn catalog_path(cache: &Path, library_id: &str) -> PathBuf {
    cache.join(library_id).join("catalog.sqlite")
}

fn media_row(path: &Path, rel: &str) -> (Option<String>, Option<String>, String, String) {
    let conn = Connection::open(path).unwrap();
    conn.query_row(
        "SELECT capture_date, capture_source, hash, date_key FROM catalog_files WHERE path = ?1",
        [rel],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )
    .unwrap()
}

fn set_row(path: &Path, rel: &str, date: &str, date_key: &str) {
    let conn = Connection::open(path).unwrap();
    conn.execute(
        "UPDATE catalog_files SET capture_date = ?1, capture_source = 'exif', date_key = ?2 \
         WHERE path = ?3",
        rusqlite::params![date, date_key, rel],
    )
    .unwrap();
}

#[test]
fn sidecar_changes_invalidate_dates_without_rehashing_or_skipping_rebuild() {
    let root = temp_dir("root");
    let cache = temp_dir("cache");
    let takeout = root.join("Takeout");
    fs::create_dir_all(&takeout).unwrap();
    let rel = "Takeout/Snapchat-1326110407.jpg";
    let media = root.join(rel);
    let sidecar = takeout.join("Snapchat-1326110407.jpg.supplemental-metadata.json");
    fs::write(&media, b"photo").unwrap();
    Library::init(&root, None, "UTC").unwrap();
    let mut lib = Library::open_for_write(&root).unwrap();
    let catalog = catalog_path(&cache, &lib.meta().library_id);

    scan_library(&lib, &cache).unwrap();
    let first = media_row(&catalog, rel);
    assert_eq!(first.0, None);

    // A sentinel hash proves a sidecar change reuses content identity.
    {
        let conn = Connection::open(&catalog).unwrap();
        conn.execute(
            "UPDATE catalog_files SET hash = 'blake3:sentinel' WHERE path = ?1",
            [rel],
        )
        .unwrap();
    }

    fs::write(
        &sidecar,
        br#"{"photoTakenTime":{"timestamp":"1704065400"}}"#,
    )
    .unwrap();
    scan_library(&lib, &cache).unwrap();
    let added = media_row(&catalog, rel);
    assert_eq!(added.0.as_deref(), Some("2023-12-31"));
    assert_eq!(added.1.as_deref(), Some("sidecar"));
    assert_eq!(added.2, "blake3:sentinel");

    fs::write(
        &sidecar,
        br#"{"photoTakenTime":{"timestamp":"1711929600"}}"#,
    )
    .unwrap();
    scan_library(&lib, &cache).unwrap();
    let edited = media_row(&catalog, rel);
    assert_eq!(edited.0.as_deref(), Some("2024-04-01"));
    assert_eq!(edited.2, "blake3:sentinel");

    let keys = {
        let conn = Connection::open(&catalog).unwrap();
        conn.query_row(
            "SELECT date_key FROM catalog_files WHERE path = ?1",
            [rel],
            |row| row.get::<_, String>(0),
        )
        .unwrap()
    };
    set_row(&catalog, rel, "1999-01-01", "old-policy");
    scan_library(&lib, &cache).unwrap();
    let policy_changed = media_row(&catalog, rel);
    assert_eq!(policy_changed.0.as_deref(), Some("2024-04-01"));
    assert_ne!(policy_changed.3, "old-policy");
    assert_eq!(policy_changed.2, "blake3:sentinel");
    assert_ne!(keys, "old-policy");

    fs::write(
        &sidecar,
        br#"{"photoTakenTime":{"timestamp":"1704065400"}}"#,
    )
    .unwrap();
    scan_library(&lib, &cache).unwrap();
    assert_eq!(media_row(&catalog, rel).0.as_deref(), Some("2023-12-31"));
    lib.update_time_zone("Asia/Manila").unwrap();
    scan_library(&lib, &cache).unwrap();
    let zoned = media_row(&catalog, rel);
    assert_eq!(zoned.0.as_deref(), Some("2024-01-01"));
    assert_eq!(zoned.2, "blake3:sentinel");

    fs::remove_file(&sidecar).unwrap();
    scan_library(&lib, &cache).unwrap();
    let removed = media_row(&catalog, rel);
    assert_eq!(removed.0, None);
    assert_eq!(removed.2, "blake3:sentinel");

    {
        let conn = Connection::open(&catalog).unwrap();
        conn.execute(
            "UPDATE catalog_meta SET value = '3' WHERE key = 'index_version'",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE catalog_files SET capture_date = '2010-01-07', capture_source = 'filename' \
             WHERE path = ?1",
            [rel],
        )
        .unwrap();
    }
    scan_library(&lib, &cache).unwrap();
    let rebuilt = media_row(&catalog, rel);
    assert_eq!(rebuilt.0, None);
    let version: String = Connection::open(&catalog)
        .unwrap()
        .query_row(
            "SELECT value FROM catalog_meta WHERE key = 'index_version'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(version, sift_media_core::date_policy::CATALOG_INDEX_VERSION);

    fs::remove_dir_all(root).ok();
    fs::remove_dir_all(cache).ok();
}
