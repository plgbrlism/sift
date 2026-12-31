use serde_json::Value;
use std::fs::{self, File, FileTimes};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn unique(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "sift-modes-cli-{tag}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

fn run(lib: &Path, cache: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sift"))
        .arg("--json")
        .arg("--cache-dir")
        .arg(cache)
        .arg("--library")
        .arg(lib)
        .args(args)
        .output()
        .unwrap()
}

fn json(out: &Output) -> Value {
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(
        out.status.success(),
        "exit {:?}: {value}",
        out.status.code()
    );
    value["data"].clone()
}

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, bytes).unwrap();
    let f = File::options().write(true).open(&p).unwrap();
    f.set_times(
        FileTimes::new().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
    )
    .unwrap();
}

fn make_lib(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    let dir = unique(tag);
    let root = dir.join("library");
    fs::create_dir_all(&root).unwrap();
    let cache = dir.join("cache");
    let out = Command::new(env!("CARGO_BIN_EXE_sift"))
        .arg("--json")
        .args(["library", "init"])
        .arg(&root)
        .arg("--time-zone")
        .arg("UTC")
        .output()
        .unwrap();
    json(&out);
    let meta_path = root.join("Sift/.sift/library.json");
    let mut meta: Value = serde_json::from_str(&fs::read_to_string(&meta_path).unwrap()).unwrap();
    meta["library_id"] = Value::String("fixture-library".into());
    fs::write(
        &meta_path,
        serde_json::to_string_pretty(&meta).unwrap() + "\n",
    )
    .unwrap();
    (dir, root, cache)
}

#[test]
fn cli_extension_plan_matches_golden_and_applies_under_mode_tree() {
    let (dir, root, cache) = make_lib("ext");
    put(&root, "files/archive.tar.gz", b"gz");
    put(&root, "files/PDF", b"pdf");
    put(&root, "files/photo.JPG", b"jpg");
    put(&root, "files/partial.part", b"partial");
    put(&root, "files/Thumbs.db", b"thumbs");
    put(&root, "dates.plan.json", b"{}");
    put(&root, "Sift/Dates/2024/old.jpg", b"old");
    let data = json(&run(
        &root,
        &cache,
        &["plan", "create", "--mode", "extension"],
    ));
    assert_eq!(data["mode"], "extension");
    let digest = data["digest"].as_str().unwrap().to_string();
    let golden = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../sift-media-core/tests/golden/modes/extension.digest"),
    )
    .unwrap();
    assert_eq!(digest, golden.trim());
    let id = data["plan_id"].as_str().unwrap().to_string();
    let applied = json(&run(&root, &cache, &["plan", "apply", &id]));
    assert_eq!(applied["state"], "applied");
    assert!(root.join("Sift/Extensions/GZ/archive.tar.gz").is_file());
    assert!(root.join("Sift/Extensions/No extension/PDF").is_file());
    assert!(root.join("Sift/Extensions/JPG/photo.JPG").is_file());
    assert!(!root.join("Extensions").exists());
    assert!(!root.join("PDF").exists());
    // Legacy plan is untouched.
    assert_eq!(fs::read(root.join("dates.plan.json")).unwrap(), b"{}");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_events_create_edit_apply_and_exclude_managed_by_default() {
    let (dir, root, cache) = make_lib("events");
    for (i, name) in [
        "IMG20240506100000.png",
        "IMG20240506110000.png",
        "IMG20240506130000.png",
    ]
    .iter()
    .enumerate()
    {
        put(
            &root,
            &format!("Pictures/{name}"),
            format!("event{i}").as_bytes(),
        );
    }
    let created = json(&run(
        &root,
        &cache,
        &[
            "plan",
            "create",
            "--mode",
            "events",
            "--gap-hours",
            "6",
            "--min-files",
            "2",
        ],
    ));
    assert_eq!(created["mode"], "events");
    let id = created["plan_id"].as_str().unwrap().to_string();
    let plan_path = root.join("Sift/.sift/plans").join(format!("{id}.json"));
    let plan: Value = serde_json::from_str(&fs::read_to_string(&plan_path).unwrap()).unwrap();
    let gid = plan["groups"][0]["group_id"].as_str().unwrap().to_string();
    let edited = json(&run(
        &root,
        &cache,
        &["plan", "edit", &id, "--split-group", &gid],
    ));
    assert_eq!(edited["groups"], 2);
    // Applying moves files only below Sift/Events.
    let applied = json(&run(&root, &cache, &["plan", "apply", &id]));
    assert_eq!(applied["state"], "applied");
    assert!(!root.join("Events").exists());
    assert!(root.join("Sift/Events").is_dir());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_one_by_one_refuses_no_input() {
    let (dir, root, cache) = make_lib("one");
    put(&root, "Pictures/a.txt", b"a");
    let out = Command::new(env!("CARGO_BIN_EXE_sift"))
        .arg("--json")
        .arg("--no-input")
        .arg("--cache-dir")
        .arg(&cache)
        .arg("--library")
        .arg(&root)
        .args(["one-by-one", "--target", "Inbox=Inbox"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["errors"][0]["code"], "invalid_input");
    assert!(root.join("Pictures/a.txt").is_file());
    let _ = fs::remove_dir_all(dir);
}
