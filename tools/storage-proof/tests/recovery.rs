use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use storage_probe::session::create_fixture_root;
use storage_probe::sqlite;
use storage_probe::{FileLock, Journal, PResult, move_no_replace, reconcile_journal, validate_journal};

fn probe_bin() -> &'static str {
    env!("CARGO_BIN_EXE_probe")
}

fn fresh_root(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = PathBuf::from(format!(
        "/tmp/opencode/storage-proof-test-{tag}-{}-{nanos}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    create_fixture_root(&root).unwrap();
    root
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn lock_excludes_another_process_and_releases_on_crash() {
    let root = fresh_root("lock");
    let lock = root.join("Sift/.sift/lock");
    let ready = root.join("results/lock-ready");
    fs::create_dir_all(ready.parent().unwrap()).unwrap();
    let mut child = Command::new(probe_bin())
        .args([
            "lock-hold",
            "--lock",
            lock.to_str().unwrap(),
            "--ready",
            ready.to_str().unwrap(),
            "--ms",
            "700",
            "--crash",
        ])
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    while !ready.exists() && start.elapsed() < Duration::from_secs(5) {
        thread::sleep(Duration::from_millis(20));
    }
    assert!(ready.exists(), "holder did not signal readiness");
    assert!(
        FileLock::try_acquire(&lock).unwrap().is_none(),
        "second process acquired a held lock"
    );
    let status = child.wait().unwrap();
    assert!(status.success());
    let start = std::time::Instant::now();
    let mut acquired = None;
    while start.elapsed() < Duration::from_secs(5) {
        acquired = FileLock::try_acquire(&lock).unwrap();
        if acquired.is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(
        acquired.is_some(),
        "stale lock was not recovered after holder died"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn no_replace_move_refuses_existing_destination_and_keeps_both() {
    let root = fresh_root("noreplace");
    let src = root.join("src.jpg");
    let dst = root.join("dst.jpg");
    fs::write(&src, b"source-data").unwrap();
    fs::write(&dst, b"existing-data").unwrap();
    let err = move_no_replace(&src, &dst).unwrap_err();
    assert!(err.contains("conflict"), "{err}");
    assert_eq!(fs::read(&src).unwrap(), b"source-data");
    assert_eq!(fs::read(&dst).unwrap(), b"existing-data");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn journal_failpoints_reconcile_without_losing_source_media() {
    let root = fresh_root("journal");
    let points = [
        "mid_intent",
        "after_intent_sync_before_mutation",
        "after_mutation_before_result",
        "after_result",
        "partial_destination",
    ];
    for point in points {
        let case_root = root.join(format!("case-{point}"));
        create_fixture_root(&case_root).unwrap();
        let status = Command::new(probe_bin())
            .args([
                "failpoint-journal",
                "--root",
                case_root.to_str().unwrap(),
                "--point",
                point,
            ])
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(86), "failpoint {point} did not exit");
        let journal = case_root.join("fixtures/journal/entries.jsonl");
        let report = reconcile_journal(&journal, &case_root).unwrap();
        let src = case_root.join("fixtures/media/src.jpg");
        let dst = case_root.join("fixtures/media/dst.jpg");
        match point {
            "mid_intent" => {
                assert!(report["torn_bytes_repaired"].as_u64().unwrap() > 0);
                assert!(src.exists());
                assert!(!dst.exists());
            }
            "after_intent_sync_before_mutation" => {
                assert_eq!(report["settled"][0]["status"], "failed_source_kept");
                assert!(src.exists());
                assert!(!dst.exists());
            }
            "after_mutation_before_result" => {
                assert_eq!(report["settled"][0]["status"], "ok_recovered");
                assert!(!src.exists());
                assert!(dst.exists());
            }
            "after_result" => {
                assert!(report["settled"].as_array().unwrap().is_empty());
                assert!(!src.exists());
                assert!(dst.exists());
            }
            "partial_destination" => {
                assert_eq!(
                    report["settled"][0]["status"],
                    "conflict_content_changed"
                );
                assert!(src.exists());
                assert!(dst.exists());
            }
            _ => unreachable!(),
        }
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn journal_rejects_bad_middle_but_repairs_torn_tail() {
    let root = fresh_root("journalintegrity");
    let path = root.join("journal.jsonl");
    let mut j = Journal::open(&path).unwrap();
    for i in 0..3 {
        j.append(&format!("op-{i}"), "intent", None, json!({"i": i}))
            .unwrap();
    }
    drop(j);
    let mut bytes = fs::read(&path).unwrap();
    let first_nl = bytes.iter().position(|b| *b == b'\n').unwrap();
    bytes[first_nl + 1] = b'[';
    fs::write(&path, bytes).unwrap();
    assert!(validate_journal(&path).is_err(), "bad middle accepted");

    let tail = root.join("tail.jsonl");
    let mut j = Journal::open(&tail).unwrap();
    for i in 0..2 {
        j.append(&format!("op-{i}"), "intent", None, json!({"i": i}))
            .unwrap();
    }
    drop(j);
    {
        let mut f = fs::OpenOptions::new().append(true).open(&tail).unwrap();
        use std::io::Write;
        f.write_all(b"{\"seq\":3,\"op_id\":\"torn\"").unwrap();
    }
    let repaired = Journal::open(&tail).unwrap();
    assert_eq!(repaired.last_seq(), 2);
    let v = validate_journal(&tail).unwrap();
    assert_eq!(v.records.len(), 2);
    assert_eq!(v.torn_bytes, 0);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn sqlite_crash_leaves_integrity_and_rebuild_does_not_touch_journal() {
    let root = fresh_root("sqlite");
    let db = root.join("cache/crash.sqlite");
    fs::create_dir_all(db.parent().unwrap()).unwrap();
    let status = Command::new(probe_bin())
        .args([
            "sqlite-crash",
            "--path",
            db.to_str().unwrap(),
            "--rows",
            "300",
        ])
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(77));
    let checked = sqlite::check(&db).unwrap();
    assert_eq!(checked["integrity"], "ok");
    assert_eq!(checked["rows"], 300);
    assert_eq!(checked["journal_mode"], "delete");
    assert_eq!(checked["wal_file_present"], false);

    let journal = root.join("journal.jsonl");
    let mut j = Journal::open(&journal).unwrap();
    j.append("op-1", "intent", Some("i1".into()), json!({"src": "a", "hash": "h"}))
        .unwrap();
    j.append("op-1", "result", Some("i1".into()), json!({"status": "ok"}))
        .unwrap();
    drop(j);
    let before = fs::read(&journal).unwrap();
    let rebuilt = sqlite::rebuild_from_journal(&root.join("cache/rebuilt.sqlite"), &journal, "lib")
        .unwrap();
    assert_eq!(rebuilt["rows"], 2);
    assert_eq!(fs::read(&journal).unwrap(), before);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn full_host_session_has_no_failed_checks() -> PResult<()> {
    let root = fresh_root("session");
    let cache = root.join("local-cache");
    fs::create_dir_all(root.join("results")).unwrap();
    let peer_result = root.join("results/peer.json");
    let session_result = root.join("results/session.json");
    let mut peer = Command::new(probe_bin())
        .args([
            "peer",
            "--root",
            root.to_str().unwrap(),
            "--local-cache",
            cache.to_str().unwrap(),
            "--result",
            peer_result.to_str().unwrap(),
            "--timeout-sec",
            "120",
            "--spawn-bin",
            probe_bin(),
        ])
        .spawn()
        .unwrap();
    thread::sleep(Duration::from_millis(150));
    let output = Command::new(probe_bin())
        .args([
            "session",
            "--root",
            root.to_str().unwrap(),
            "--local-cache",
            cache.to_str().unwrap(),
            "--result",
            session_result.to_str().unwrap(),
            "--peer-wait-sec",
            "20",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "session failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let status = peer.wait().unwrap();
    assert!(status.success(), "peer exited with {status}");
    let session = read_json(&session_result);
    assert_eq!(session["failed_checks"], 0, "{session}");
    assert_eq!(session["session_status"], "incomplete");
    assert_eq!(session["gate_claim"], false);
    let checks = session["checks"].as_array().unwrap();
    assert!(checks.iter().any(|c| c["id"] == "lock_app_holder_blocks_termux"));
    assert!(checks.iter().any(|c| c["id"] == "journal_crash_recovery"));
    assert!(checks.iter().any(|c| c["id"] == "sqlite_shared_bench_app_and_peer"));
    let peer_json = read_json(&peer_result);
    assert_eq!(peer_json["surface"], "termux");
    assert_eq!(peer_json["requests_failed"], 0);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
