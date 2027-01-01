use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use sift_media_core::library::Library;

#[test]
fn legacy_sift_state_migrates_to_hidden_root_state() {
    let root = std::env::temp_dir().join(format!(
        "sift-state-migration-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    Library::init(&root, None, "UTC").unwrap();
    let legacy = root.join("Sift").join(".sift");
    fs::create_dir_all(&legacy).unwrap();
    fs::rename(root.join(".sift"), &legacy).unwrap();

    let meta_path = legacy.join("library.json");
    let mut meta: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&meta_path).unwrap()).unwrap();
    meta["managed_tree"] = serde_json::Value::String("Sift".into());
    meta["state_dir"] = serde_json::Value::String("Sift/.sift".into());
    fs::write(
        &meta_path,
        serde_json::to_string_pretty(&meta).unwrap() + "\n",
    )
    .unwrap();

    let lib = Library::open_for_write(&root).unwrap();
    assert_eq!(lib.state_dir(), root.join(".sift"));
    assert!(root.join(".sift").join("library.json").is_file());
    assert!(!legacy.exists());
    drop(lib);
    fs::remove_dir_all(&root).unwrap();
}
