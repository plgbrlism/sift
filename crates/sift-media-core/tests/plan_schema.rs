use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use sift_media_core::canonical::blake3_digest;
use sift_media_core::journal::{EntryRecord, append_entry, read_entries};
use sift_media_core::library::Library;
use sift_media_core::paths::RelPath;
use sift_media_core::plan::{
    Granularity, Layout, PlanAction, PlanFile, PlanGroup, PlanItem, PlanMode, PlanOptions,
    PlanStatus, group_id, item_id,
};

fn temp_dir(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "sift-core-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

fn sample_plan() -> PlanFile {
    let library_id = "library-a";
    let source = RelPath::parse("Pictures/a.jpg").unwrap();
    let destination = RelPath::parse("Sift/Dates/2026-12/week-2/a.jpg").unwrap();
    let mode = PlanMode::DateCalendar;
    let group_dest = RelPath::parse("Sift/Dates/2026-12/week-2").unwrap();
    let gid = group_id(library_id, mode, &group_dest, "2026-12/week-2");
    let item = PlanItem {
        item_id: item_id(library_id, &source, "blake3:abc"),
        source,
        source_scope: Default::default(),
        kind: "image".into(),
        content_hash: "blake3:abc".into(),
        size: 10,
        mtime_ns: 123,
        capture_date: Some("2026-12-09".into()),
        capture_source: Some("exif".into()),
        capture_datetime: None,
        group_id: Some(gid.clone()),
        destination,
        destination_scope: Default::default(),
        source_external: None,
        destination_external: None,
        action: PlanAction::Move,
        reason: "date.exif".into(),
        warnings: vec![],
    };
    PlanFile::new_sort(
        library_id,
        3,
        mode,
        PlanOptions {
            granularity: Some(Granularity::Week),
            layout: Some(Layout::Flat),
            time_zone: Some("Asia/Kolkata".into()),
            day_names: BTreeMap::new(),
            gap_hours: None,
            min_files: None,
            date_source: None,
        },
        vec![PlanGroup {
            group_id: gid,
            label: "2026-12/week-2".into(),
            destination: group_dest,
            editable: true,
            mergeable: true,
            item_count: 1,
        }],
        vec![item],
        vec![],
    )
    .unwrap()
}

#[test]
fn digest_is_deterministic_and_excludes_lifecycle_metadata() {
    let a = sample_plan();
    let mut b = sample_plan();
    b.plan_id = "p-different".into();
    b.created_at = "2026-12-31T00:00:00Z".into();
    b.core_version = "9.9.9".into();
    b.status = PlanStatus::Applied;
    b.operation_id = Some("op-x".into());
    assert_eq!(a.digest, b.digest);
    b.validate_shape().unwrap();
    assert_ne!(a.digest, {
        let mut c = sample_plan();
        c.items[0].destination = RelPath::parse("Sift/Dates/2026-12/week-2/x.jpg").unwrap();
        let _ = c.seal();
        c.digest
    });
}

#[test]
fn digest_matches_golden_canonical_vector() {
    let plan = sample_plan();
    let digest = blake3_digest(
        "sift.plan.v1",
        &serde_json::json!({"a": 1, "b": [true, "x"]}),
    )
    .unwrap();
    assert_eq!(
        digest,
        "blake3:c7dd4aa568b326e4077560d6f6dfbf98220bcb961df76a5dd97f6bad21587a3c"
    );
    assert!(plan.validate_shape().is_ok());
}

#[test]
fn strict_schema_rejects_unknown_fields_and_bad_digest() {
    let plan = sample_plan();
    let mut value = serde_json::to_value(&plan).unwrap();
    value["unexpected"] = serde_json::json!(true);
    assert!(PlanFile::parse(&serde_json::to_vec(&value).unwrap()).is_err());

    let mut value = serde_json::to_value(&plan).unwrap();
    value["items"][0]["action"] = serde_json::json!("move");
    value["items"][0]["destination"] = serde_json::json!("Sift/Dates/2026-12/week-2/other.jpg");
    assert!(PlanFile::parse(&serde_json::to_vec(&value).unwrap()).is_err());
}

#[test]
fn golden_plan_fixture_parses_with_sealed_digest() {
    let text = include_str!("fixtures/plan-v1.golden.json");
    let plan = PlanFile::parse(text.as_bytes()).unwrap();
    assert_eq!(plan.plan_id, "p-golden");
    assert_eq!(
        plan.digest,
        "blake3:06029a8680e930ad327208a2c7905e26fe11b77cbeee8ccd26246ea9e7c3f12f"
    );
}

#[test]
fn deterministic_ids_change_with_identity_and_path() {
    let p1 = RelPath::parse("Pictures/a.jpg").unwrap();
    let p2 = RelPath::parse("Pictures/b.jpg").unwrap();
    assert_eq!(item_id("lib", &p1, "h"), item_id("lib", &p1, "h"));
    assert_ne!(item_id("lib", &p1, "h"), item_id("other", &p1, "h"));
    assert_ne!(item_id("lib", &p1, "h"), item_id("lib", &p2, "h"));

    let d1 = RelPath::parse("Sift/Dates/2026-12/week-1").unwrap();
    let d2 = RelPath::parse("Sift/Dates/2026-12/week-2").unwrap();
    assert_eq!(
        group_id("lib", PlanMode::DateCalendar, &d1, "x"),
        group_id("lib", PlanMode::DateCalendar, &d1, "x")
    );
    assert_ne!(
        group_id("lib", PlanMode::DateCalendar, &d1, "x"),
        group_id("lib", PlanMode::DateCalendar, &d2, "x")
    );
}

#[test]
fn journal_checksum_and_middle_line_integrity() {
    let root = temp_dir("journal");
    Library::init(&root.join("lib"), None, "UTC").unwrap();
    let lib = Library::open(&root.join("lib")).unwrap();
    let make = |seq: u64| EntryRecord {
        seq,
        op_id: "op-1".into(),
        kind: "move".into(),
        phase: "intent".into(),
        item_id: "i-1".into(),
        path_scope: "library".into(),
        src: Some("Pictures/a.jpg".into()),
        dst: Some("Sift/Dates/2026-12/week-2/a.jpg".into()),
        hash: Some("blake3:abc".into()),
        status: None,
        error: None,
        ts: "2026-12-31T00:00:00Z".into(),
        checksum: String::new(),
    };
    append_entry(&lib, |seq| Ok(make(seq))).unwrap();
    append_entry(&lib, |seq| Ok(make(seq))).unwrap();
    assert_eq!(read_entries(&lib).unwrap().len(), 2);
    let path = lib.journal_dir().join("entries.jsonl");
    let text = fs::read_to_string(&path).unwrap();
    let mut lines: Vec<&str> = text.lines().collect();
    lines[0] = "{\"bad\":true}";
    fs::write(&path, format!("{}\n{}\n", lines[0], lines[1])).unwrap();
    assert!(read_entries(&lib).is_err());
    let _ = lib.meta();
    let _ = root;
}
