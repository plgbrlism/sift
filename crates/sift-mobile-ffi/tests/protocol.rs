use serde_json::{Value, json};
use sift_mobile_ffi::protocol;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("sift-ffi-{tag}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn parse(text: String) -> Value {
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("bad JSON {e}: {text}"))
}

fn wait_job(handle: u64, job_id: &str) -> Value {
    for _ in 0..1000 {
        let status = parse(protocol::call(
            handle,
            &json!({"version":1,"op":"job.status","payload":{"job_id":job_id}}).to_string(),
        ));
        assert!(
            status["ok"].as_bool().unwrap(),
            "job.status failed: {status}"
        );
        let result = &status["result"];
        let state = result["state"].as_str().unwrap();
        if matches!(state, "succeeded" | "failed" | "stopped") {
            return result.clone();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("job did not finish");
}

#[test]
fn rejects_bad_protocol_input() {
    let bad = parse(protocol::open(
        &json!({"version":2,"op":"library.open","payload":{}}).to_string(),
    ));
    assert!(!bad["ok"].as_bool().unwrap());
    assert_eq!(bad["error"]["code"], "invalid_input");
    assert_eq!(bad["error"]["stage"], "protocol.version");

    let unknown = parse(protocol::call(
        99,
        &json!({"version":1,"op":"nope","payload":{}}).to_string(),
    ));
    assert!(!unknown["ok"].as_bool().unwrap());
    assert_eq!(unknown["error"]["code"], "invalid_input");
}

#[test]
fn date_plan_apply_history_and_undo_share_state() {
    let root = temp_dir("root");
    let cache = temp_dir("cache");
    let opened = parse(protocol::open(
        &json!({
            "version":1,
            "op":"library.init",
            "request_id":"init-1",
            "payload":{
                "root": root.display().to_string(),
                "cache_dir": cache.display().to_string(),
                "name":"Phone",
                "time_zone":"UTC"
            }
        })
        .to_string(),
    ));
    assert!(opened["ok"].as_bool().unwrap(), "open failed: {opened}");
    let handle = opened["result"]["handle"].as_u64().unwrap();
    for i in [1u32, 2, 3] {
        fs::write(
            root.join(format!("IMG_2024010{i}.jpg")),
            format!("photo-{i}"),
        )
        .unwrap();
    }

    let created = parse(protocol::start_job(
        handle,
        &json!({"version":1,"op":"plan.create","payload":{"mode":"date.calendar","granularity":"month","layout":"flat"}}).to_string(),
    ));
    assert!(created["ok"].as_bool().unwrap(), "create failed: {created}");
    let job = wait_job(handle, created["result"]["job_id"].as_str().unwrap());
    assert_eq!(job["state"], "succeeded", "create job: {job}");
    let plan_id = job["result"]["plan_id"].as_str().unwrap().to_string();
    assert_eq!(job["result"]["moves"], 3);

    let summary = parse(protocol::call(
        handle,
        &json!({"version":1,"op":"plan.summary","payload":{"plan_id":plan_id}}).to_string(),
    ));
    assert_eq!(summary["result"]["moves"], 3);
    assert_eq!(summary["result"]["stale"], false);

    let groups = parse(protocol::call(
        handle,
        &json!({"version":1,"op":"plan.groups","payload":{"plan_id":plan_id}}).to_string(),
    ));
    assert_eq!(groups["result"]["total"], 1);
    let group_id = groups["result"]["groups"][0]["group_id"].as_str().unwrap();

    let items = parse(protocol::call(
        handle,
        &json!({"version":1,"op":"plan.items","payload":{"plan_id":plan_id,"group_id":group_id}})
            .to_string(),
    ));
    assert_eq!(items["result"]["total"], 3);
    let item_id = items["result"]["items"][0]["item_id"].as_str().unwrap();

    let preview = parse(protocol::call(
        handle,
        &json!({"version":1,"op":"plan.preview.edit","payload":{"plan_id":plan_id,"edit":{"exclude":[item_id]}}}).to_string(),
    ));
    assert_eq!(preview["result"]["moves"], 2);
    let before = parse(protocol::call(
        handle,
        &json!({"version":1,"op":"plan.summary","payload":{"plan_id":plan_id}}).to_string(),
    ));
    assert_eq!(before["result"]["moves"], 3, "preview must not write");

    let applied = parse(protocol::start_job(
        handle,
        &json!({"version":1,"op":"plan.apply","payload":{"plan_id":plan_id}}).to_string(),
    ));
    let job = wait_job(handle, applied["result"]["job_id"].as_str().unwrap());
    assert_eq!(job["state"], "succeeded", "apply job: {job}");
    assert_eq!(job["result"]["state"], "applied");
    assert_eq!(job["result"]["moved"], 3);
    let operation_id = job["result"]["operation_id"].as_str().unwrap().to_string();
    assert!(root.join("2024/01-January/IMG_20240101.jpg").is_file());

    let history = parse(protocol::call(
        handle,
        &json!({"version":1,"op":"history.list","payload":{}}).to_string(),
    ));
    assert_eq!(history["result"]["total"], 1);
    assert_eq!(history["result"]["operations"][0]["state"], "applied");
    assert_eq!(history["result"]["operations"][0]["counts"]["moved"], 3);

    let detail = parse(protocol::call(
        handle,
        &json!({"version":1,"op":"history.detail","payload":{"operation_id":operation_id}})
            .to_string(),
    ));
    assert_eq!(detail["result"]["total_items"], 3);
    assert_eq!(detail["result"]["items"][0]["status"], "ok");

    let prepared = parse(protocol::call(
        handle,
        &json!({"version":1,"op":"undo.prepare","payload":{"operation_id":operation_id}})
            .to_string(),
    ));
    assert!(
        prepared["ok"].as_bool().unwrap(),
        "prepare failed: {prepared}"
    );
    let undo_plan = prepared["result"]["plan"]["plan_id"]
        .as_str()
        .unwrap()
        .to_string();
    let undo = parse(protocol::start_job(
        handle,
        &json!({"version":1,"op":"undo.apply","payload":{"plan_id":undo_plan,"operation_id":operation_id}}).to_string(),
    ));
    let job = wait_job(handle, undo["result"]["job_id"].as_str().unwrap());
    assert_eq!(job["state"], "succeeded", "undo job: {job}");
    assert_eq!(job["result"]["all_restored"], true);
    for i in [1u32, 2, 3] {
        assert!(root.join(format!("IMG_2024010{i}.jpg")).is_file());
    }
    let history = parse(protocol::call(
        handle,
        &json!({"version":1,"op":"history.list","payload":{}}).to_string(),
    ));
    let ops = history["result"]["operations"].as_array().unwrap();
    assert!(ops.iter().any(|op| op["state"] == "undone"));
    assert!(
        ops.iter()
            .any(|op| op["kind"] == "undo" && op["state"] == "applied")
    );

    let closed = parse(protocol::close(handle));
    assert_eq!(closed["result"]["closed"], true);
    fs::remove_dir_all(root).ok();
    fs::remove_dir_all(cache).ok();
}

#[test]
fn combined_exact_duplicate_plan_is_additive() {
    let root = temp_dir("dup-root");
    let cache = temp_dir("dup-cache");
    let opened = parse(protocol::open(
        &json!({
            "version":1,
            "op":"library.init",
            "payload":{
                "root":root.display().to_string(),
                "cache_dir":cache.display().to_string(),
                "name":"Phone",
                "time_zone":"UTC"
            }
        })
        .to_string(),
    ));
    assert!(opened["ok"].as_bool().unwrap(), "{opened}");
    let handle = opened["result"]["handle"].as_u64().unwrap();
    fs::create_dir_all(root.join("Pictures")).unwrap();
    fs::write(root.join("Pictures/a.jpg"), b"same").unwrap();
    fs::write(root.join("Pictures/b.jpg"), b"same").unwrap();

    let created = parse(protocol::start_job(
        handle,
        &json!({"version":1,"op":"plan.create","payload":{
            "mode":"date.calendar","granularity":"year","layout":"flat",
            "include_exact_duplicates":true
        }})
        .to_string(),
    ));
    assert!(created["ok"].as_bool().unwrap(), "{created}");
    let job = wait_job(handle, created["result"]["job_id"].as_str().unwrap());
    assert_eq!(job["state"], "succeeded", "{job}");
    assert_eq!(job["result"]["duplicates"]["active"], true);
    assert_eq!(job["result"]["duplicates"]["copies"], 1);
    let plan_id = job["result"]["plan_id"].as_str().unwrap().to_string();

    let applied = parse(protocol::start_job(
        handle,
        &json!({"version":1,"op":"plan.apply","payload":{"plan_id":plan_id}}).to_string(),
    ));
    let job = wait_job(handle, applied["result"]["job_id"].as_str().unwrap());
    assert_eq!(job["state"], "succeeded", "{job}");
    assert_eq!(job["result"]["duplicates"], 1);
    assert!(!root.join("Pictures/b.jpg").exists());
    let op = job["result"]["operation_id"].as_str().unwrap().to_string();

    let undo = parse(protocol::call(
        handle,
        &json!({"version":1,"op":"undo.prepare","payload":{"operation_id":op}}).to_string(),
    ));
    assert!(undo["ok"].as_bool().unwrap(), "{undo}");
    let undo_plan = undo["result"]["plan"]["plan_id"]
        .as_str()
        .unwrap()
        .to_string();
    let applied = parse(protocol::start_job(
        handle,
        &json!({"version":1,"op":"plan.apply","payload":{"plan_id":undo_plan}}).to_string(),
    ));
    let job = wait_job(handle, applied["result"]["job_id"].as_str().unwrap());
    assert_eq!(job["state"], "succeeded", "{job}");
    assert!(root.join("Pictures/a.jpg").is_file());
    assert!(root.join("Pictures/b.jpg").is_file());
}
