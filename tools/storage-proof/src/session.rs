use crate::sqlite;
use crate::{
    FileLock, Journal, JournalRecord, PResult, append_synthetic, atomic_write, ctx, list_temps,
    probe_fsync, probe_no_replace, read_envelope, reconcile_journal, sleep_ms, sync_dir, unix_ms,
    unique_id, validate_journal, wait_for_file, write_envelope_atomic,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const MARKER: &str = ".sift-storage-proof";

#[derive(Debug, Serialize, Deserialize)]
struct Request {
    id: u64,
    op: String,
    params: Value,
}

#[derive(Debug, Serialize, Deserialize)]
struct Response {
    id: u64,
    ok: bool,
    result: Value,
    error: Option<String>,
}

pub fn metadata() -> Value {
    let uid = unsafe { libc::getuid() };
    let executable = std::env::current_exe()
        .ok()
        .map(|p| p.display().to_string());
    let uname = Command::new("uname").arg("-a").output().ok().map(|o| {
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    });
    let getprop = |key: &str| -> Option<String> {
        Command::new("getprop")
            .arg(key)
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    };
    json!({
        "uid": uid,
        "executable": executable,
        "uname": uname,
        "android_api": getprop("ro.build.version.sdk"),
        "android_release": getprop("ro.build.version.release"),
        "fingerprint": getprop("ro.build.fingerprint"),
        "model": getprop("ro.product.model"),
        "mediaprovider_version": getprop("ro.build.version.security_patch"),
    })
}

fn marker_identity(root: &Path) -> PResult<Value> {
    use std::os::unix::fs::MetadataExt;
    let meta = fs::metadata(root.join(MARKER))
        .map_err(|e| ctx(&format!("stat marker in {}", root.display()), e))?;
    Ok(json!({"dev": meta.dev(), "ino": meta.ino()}))
}

fn write_json_atomic(path: &Path, value: &Value) -> PResult<()> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| ctx("serialize json", e))?;
    atomic_write(path, &bytes, None)
}

fn read_json(path: &Path) -> PResult<Value> {
    let bytes = fs::read(path).map_err(|e| ctx(&format!("read {}", path.display()), e))?;
    serde_json::from_slice(&bytes).map_err(|e| ctx(&format!("parse {}", path.display()), e))
}

fn ipc_dir(root: &Path) -> PathBuf {
    root.join("_ipc")
}

fn request_path(root: &Path) -> PathBuf {
    ipc_dir(root).join("request.json")
}

fn response_path(root: &Path) -> PathBuf {
    ipc_dir(root).join("response.json")
}

struct PeerClient {
    root: PathBuf,
    next_id: u64,
}

impl PeerClient {
    fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            next_id: 1,
        }
    }

    fn send(&mut self, op: &str, params: Value) -> PResult<u64> {
        let id = self.next_id;
        self.next_id += 1;
        let req = Request {
            id,
            op: op.to_string(),
            params,
        };
        let bytes = serde_json::to_vec(&req).map_err(|e| ctx("serialize request", e))?;
        atomic_write(&request_path(&self.root), &bytes, None)?;
        Ok(id)
    }

    fn wait(&self, id: u64, timeout: Duration) -> PResult<Response> {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if let Ok(bytes) = fs::read(response_path(&self.root))
                && let Ok(resp) = serde_json::from_slice::<Response>(&bytes)
                && resp.id == id
            {
                return Ok(resp);
            }
            sleep_ms(20);
        }
        Err(format!("timeout waiting for peer response to request {id}"))
    }

    fn call(&mut self, op: &str, params: Value, timeout: Duration) -> PResult<Value> {
        let id = self.send(op, params)?;
        let resp = self.wait(id, timeout)?;
        if resp.ok {
            Ok(resp.result)
        } else {
            Err(resp.error.unwrap_or_else(|| format!("peer {op} failed")))
        }
    }
}

fn spawn_self(bin: &Path, args: &[String]) -> PResult<std::process::ExitStatus> {
    Command::new(bin)
        .args(args)
        .status()
        .map_err(|e| ctx(&format!("spawn {}", bin.display()), e))
}

fn execute_request(
    root: &Path,
    local_cache: &Path,
    bin: &Path,
    req: &Request,
) -> PResult<Value> {
    match req.op.as_str() {
        "ping" => Ok(json!({
            "pong": true,
            "metadata": metadata(),
            "root": root,
            "marker_identity": marker_identity(root)?,
        })),
        "shutdown" => Ok(json!({"shutdown": true})),
        "try_lock" => {
            let lock_path = root.join(req.params["lock_rel"].as_str().unwrap_or("Sift/.sift/lock"));
            let lock = FileLock::try_acquire(&lock_path)?;
            let acquired = lock.is_some();
            drop(lock);
            Ok(json!({"acquired": acquired}))
        }
        "hold_lock" => {
            let lock_path = root.join("Sift/.sift/lock");
            let ready = root.join(req.params["ready_rel"].as_str().ok_or("missing ready_rel")?);
            let release = root.join(req.params["release_rel"].as_str().ok_or("missing release_rel")?);
            let timeout_ms = req.params["timeout_ms"].as_u64().unwrap_or(30_000);
            let lock = FileLock::acquire(&lock_path)?;
            atomic_write(&ready, b"ready", None)?;
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(timeout_ms) {
                if release.exists() {
                    drop(lock);
                    return Ok(json!({"acquired": true, "released": true}));
                }
                sleep_ms(20);
            }
            drop(lock);
            Err("hold_lock timed out".into())
        }
        "spawn_lock_death" => {
            let ready = root.join(req.params["ready_rel"].as_str().ok_or("missing ready_rel")?);
            let hold_ms = req.params["hold_ms"].as_u64().unwrap_or(1500);
            let lock = root.join("Sift/.sift/lock");
            let args = vec![
                "lock-hold".into(),
                "--lock".into(),
                lock.display().to_string(),
                "--ready".into(),
                ready.display().to_string(),
                "--ms".into(),
                hold_ms.to_string(),
                "--crash".into(),
            ];
            let child = Command::new(bin)
                .args(&args)
                .spawn()
                .map_err(|e| ctx("spawn lock-hold child", e))?;
            Ok(json!({"spawned": true, "pid": child.id()}))
        }
        "replace_reader" => {
            let target = root.join(req.params["target_rel"].as_str().ok_or("missing target_rel")?);
            let ready = root.join(req.params["ready_rel"].as_str().ok_or("missing ready_rel")?);
            let stop = root.join(req.params["stop_rel"].as_str().ok_or("missing stop_rel")?);
            let timeout_ms = req.params["timeout_ms"].as_u64().unwrap_or(30_000);
            atomic_write(&ready, b"ready", None)?;
            let start = Instant::now();
            let mut reads = 0u64;
            let mut bad = 0u64;
            let mut last_generation = 0u64;
            let mut first_error: Option<String> = None;
            while start.elapsed() < Duration::from_millis(timeout_ms) && !stop.exists() {
                match read_envelope(&target) {
                    Ok(env) => {
                        reads += 1;
                        last_generation = env.generation;
                    }
                    Err(e) => {
                        bad += 1;
                        if first_error.is_none() {
                            first_error = Some(e);
                        }
                    }
                }
            }
            Ok(json!({
                "reads": reads,
                "bad": bad,
                "last_generation": last_generation,
                "first_error": first_error,
            }))
        }
        "replace_writer" => {
            let target = root.join(req.params["target_rel"].as_str().ok_or("missing target_rel")?);
            let ready = root.join(req.params["ready_rel"].as_str().ok_or("missing ready_rel")?);
            let done = root.join(req.params["done_rel"].as_str().ok_or("missing done_rel")?);
            let iterations = req.params["iterations"].as_u64().unwrap_or(100);
            let size = req.params["size"].as_u64().unwrap_or(8192) as usize;
            atomic_write(&ready, b"ready", None)?;
            for i in 0..iterations {
                write_envelope_atomic(&target, i + 1, size, None)?;
            }
            atomic_write(&done, b"done", None)?;
            Ok(json!({"writes": iterations}))
        }
        "no_replace_probe" => probe_no_replace(&root.join(req.params["dir_rel"].as_str().ok_or("missing dir_rel")?)),
        "fsync_probe" => probe_fsync(&root.join(req.params["dir_rel"].as_str().ok_or("missing dir_rel")?)),
        "append_synthetic" => {
            let lock = root.join("Sift/.sift/lock");
            let journal = root.join(req.params["journal_rel"].as_str().ok_or("missing journal_rel")?);
            let count = req.params["count"].as_u64().unwrap_or(100) as usize;
            let prefix = req.params["prefix"].as_str().unwrap_or("peer");
            append_synthetic(&lock, &journal, count, prefix)
        }
        "journal_failpoint" => {
            let work_root = root.join(req.params["root_rel"].as_str().ok_or("missing root_rel")?);
            let point = req.params["point"].as_str().ok_or("missing point")?;
            let args = vec![
                "failpoint-journal".into(),
                "--root".into(),
                work_root.display().to_string(),
                "--point".into(),
                point.to_string(),
            ];
            let status = spawn_self(bin, &args)?;
            Ok(json!({"exit_code": status.code(), "point": point}))
        }
        "atomic_failpoint" => {
            let target = root.join(req.params["target_rel"].as_str().ok_or("missing target_rel")?);
            let point = req.params["point"].as_str().ok_or("missing point")?;
            let generation = req.params["generation"].as_u64().unwrap_or(1);
            let size = req.params["size"].as_u64().unwrap_or(4096);
            let args = vec![
                "failpoint-atomic".into(),
                "--path".into(),
                target.display().to_string(),
                "--point".into(),
                point.to_string(),
                "--generation".into(),
                generation.to_string(),
                "--size".into(),
                size.to_string(),
            ];
            let status = spawn_self(bin, &args)?;
            Ok(json!({"exit_code": status.code(), "point": point}))
        }
        "sqlite_bench" => {
            let db = root.join(req.params["db_rel"].as_str().ok_or("missing db_rel")?);
            let rows = req.params["rows"].as_u64().unwrap_or(10_000) as usize;
            let library_id = req.params["library_id"].as_str().unwrap_or("proof");
            sqlite::bench(&db, rows, library_id)
        }
        "sqlite_bench_local" => {
            let rows = req.params["rows"].as_u64().unwrap_or(10_000) as usize;
            let name = format!("sift-storage-proof-local-{rows}.sqlite");
            sqlite::bench(&local_cache.join(name), rows, "proof-local")
        }
        "sqlite_check" => sqlite::check(&root.join(req.params["db_rel"].as_str().ok_or("missing db_rel")?)),
        "sqlite_crash" => {
            let db = root.join(req.params["db_rel"].as_str().ok_or("missing db_rel")?);
            let rows = req.params["rows"].as_u64().unwrap_or(1000);
            let args = vec![
                "sqlite-crash".into(),
                "--path".into(),
                db.display().to_string(),
                "--rows".into(),
                rows.to_string(),
            ];
            let status = spawn_self(bin, &args)?;
            Ok(json!({"exit_code": status.code()}))
        }
        "sqlite_rebuild" => {
            let db = root.join(req.params["db_rel"].as_str().ok_or("missing db_rel")?);
            let journal = root.join(req.params["journal_rel"].as_str().ok_or("missing journal_rel")?);
            let library_id = req.params["library_id"].as_str().unwrap_or("proof");
            sqlite::rebuild_from_journal(&db, &journal, library_id)
        }
        other => Err(format!("unknown peer operation: {other}")),
    }
}

pub fn run_peer(
    root: &Path,
    local_cache: &Path,
    result_path: &Path,
    timeout: Duration,
    bin: Option<PathBuf>,
) -> PResult<Value> {
    if !root.join(MARKER).is_file() {
        return Err(format!("fixture root missing {} marker", MARKER));
    }
    fs::create_dir_all(local_cache).map_err(|e| ctx("create local cache", e))?;
    fs::create_dir_all(ipc_dir(root)).map_err(|e| ctx("create ipc dir", e))?;
    let bin = bin
        .or_else(|| std::env::current_exe().ok())
        .ok_or("cannot resolve probe executable")?;
    let started = unix_ms();
    let start = Instant::now();
    let mut last_id = 0u64;
    let mut handled = 0u64;
    let mut failed = 0u64;
    loop {
        if start.elapsed() > timeout {
            break;
        }
        let Ok(bytes) = fs::read(request_path(root)) else {
            sleep_ms(20);
            continue;
        };
        let Ok(req) = serde_json::from_slice::<Request>(&bytes) else {
            sleep_ms(20);
            continue;
        };
        if req.id <= last_id {
            sleep_ms(20);
            continue;
        }
        last_id = req.id;
        let (ok, result, error) = match execute_request(root, local_cache, &bin, &req) {
            Ok(v) => (true, v, None),
            Err(e) => {
                failed += 1;
                (false, Value::Null, Some(e))
            }
        };
        handled += 1;
        let resp = Response {
            id: req.id,
            ok,
            result,
            error,
        };
        let resp_bytes = serde_json::to_vec(&resp).map_err(|e| ctx("serialize response", e))?;
        atomic_write(&response_path(root), &resp_bytes, None)?;
        if req.op == "shutdown" {
            break;
        }
    }
    let report = json!({
        "schema_version": 1,
        "surface": "termux",
        "started_unix_ms": started,
        "finished_unix_ms": unix_ms(),
        "root": root,
        "local_cache": local_cache,
        "metadata": metadata(),
        "requests_handled": handled,
        "requests_failed": failed,
    });
    write_json_atomic(result_path, &report)?;
    Ok(report)
}

fn add_check(checks: &mut Vec<Value>, id: &str, f: impl FnOnce() -> PResult<Value>) {
    let started = unix_ms();
    match f() {
        Ok(details) => checks.push(json!({
            "id": id,
            "status": "pass",
            "started_unix_ms": started,
            "finished_unix_ms": unix_ms(),
            "details": details,
        })),
        Err(e) => checks.push(json!({
            "id": id,
            "status": "fail",
            "started_unix_ms": started,
            "finished_unix_ms": unix_ms(),
            "error": e,
        })),
    }
}

fn check_marker(root: &Path) -> PResult<()> {
    if !root.is_dir() {
        return Err(format!("fixture root does not exist: {}", root.display()));
    }
    if !root.join(MARKER).is_file() {
        return Err(format!("fixture root missing {} marker", MARKER));
    }
    Ok(())
}

fn ensure_subdirs(root: &Path) -> PResult<()> {
    for dir in ["_ipc", "results", "fixtures", "Sift/.sift"] {
        fs::create_dir_all(root.join(dir)).map_err(|e| ctx(&format!("create {dir}"), e))?;
    }
    Ok(())
}

fn clear_ipc(root: &Path) -> PResult<()> {
    for p in [request_path(root), response_path(root)] {
        if p.exists() {
            fs::remove_file(&p).map_err(|e| ctx(&format!("remove {}", p.display()), e))?;
        }
    }
    Ok(())
}

fn app_lock(root: &Path) -> PResult<FileLock> {
    FileLock::acquire(&root.join("Sift/.sift/lock"))
}

fn app_try_lock(root: &Path) -> PResult<bool> {
    let lock = FileLock::try_acquire(&root.join("Sift/.sift/lock"))?;
    let acquired = lock.is_some();
    drop(lock);
    Ok(acquired)
}

fn corrupt_middle_line(path: &Path) -> PResult<()> {
    let mut bytes = fs::read(path).map_err(|e| ctx("read journal for corruption", e))?;
    let first_newline = bytes
        .iter()
        .position(|b| *b == b'\n')
        .ok_or("journal has no first line")?;
    let second = first_newline + 1;
    if second >= bytes.len() {
        return Err("journal has no second line".into());
    }
    bytes[second] = if bytes[second] == b'{' { b'[' } else { b'{' };
    fs::write(path, bytes).map_err(|e| ctx("write corrupted journal", e))
}

pub fn run_session(
    root: &Path,
    result_path: &Path,
    local_cache: &Path,
    device: Value,
    peer_wait: Duration,
) -> PResult<Value> {
    check_marker(root)?;
    ensure_subdirs(root)?;
    clear_ipc(root)?;
    fs::create_dir_all(local_cache).map_err(|e| ctx("create local cache", e))?;
    let started = unix_ms();
    let mut checks: Vec<Value> = Vec::new();
    let mut client = PeerClient::new(root);

    let ping = client.call("ping", json!({}), peer_wait);
    match ping {
        Ok(pong) => {
            let local_identity = marker_identity(root)?;
            let same_identity = pong["marker_identity"] == local_identity;
            checks.push(json!({
                "id": "peer_reachable",
                "status": "pass",
                "started_unix_ms": unix_ms(),
                "finished_unix_ms": unix_ms(),
                "details": pong,
            }));
            checks.push(json!({
                "id": "same_marker_inode_across_views",
                "status": if same_identity { "pass" } else { "fail" },
                "started_unix_ms": unix_ms(),
                "finished_unix_ms": unix_ms(),
                "details": {
                    "app": local_identity,
                    "peer": if same_identity { json!("same") } else { json!("different") },
                },
            }));
        }
        Err(e) => {
            checks.push(json!({
                "id": "peer_reachable",
                "status": "fail",
                "started_unix_ms": unix_ms(),
                "finished_unix_ms": unix_ms(),
                "error": e,
            }));
            let report = json!({
                "schema_version": 1,
                "surface": "app",
                "session_status": "fail",
                "started_unix_ms": started,
                "finished_unix_ms": unix_ms(),
                "root": root,
                "local_cache": local_cache,
                "metadata": metadata(),
                "device": device,
                "checks": checks,
            });
            write_json_atomic(result_path, &report)?;
            return Ok(report);
        }
    }

    let work = root.join("fixtures").join(format!("session-{}", unique_id("run")));
    fs::create_dir_all(&work).map_err(|e| ctx("create session work dir", e))?;
    let work_rel = |p: &Path| -> String {
        p.strip_prefix(root)
            .unwrap_or(p)
            .to_string_lossy()
            .replace('\\', "/")
    };

    add_check(&mut checks, "lock_app_holder_blocks_termux", || {
        let lock = app_lock(root)?;
        let resp = client.call(
            "try_lock",
            json!({"lock_rel": "Sift/.sift/lock"}),
            Duration::from_secs(10),
        )?;
        drop(lock);
        let acquired = resp["acquired"].as_bool().unwrap_or(false);
        if acquired {
            return Err("Termux acquired lock while app held it".into());
        }
        Ok(json!({"termux_acquired": acquired}))
    });

    add_check(&mut checks, "lock_termux_holder_blocks_app", || {
        let ready_rel = format!("{}/termux-lock-ready", work_rel(&work));
        let release_rel = format!("{}/termux-lock-release", work_rel(&work));
        let ready = root.join(&ready_rel);
        let release = root.join(&release_rel);
        let id = client.send(
            "hold_lock",
            json!({"ready_rel": ready_rel, "release_rel": release_rel, "timeout_ms": 30_000}),
        )?;
        if !wait_for_file(&ready, Duration::from_secs(10)) {
            return Err("Termux did not signal lock readiness".into());
        }
        let app_acquired = app_try_lock(root)?;
        atomic_write(&release, b"release", None)?;
        let resp = client.wait(id, Duration::from_secs(15))?;
        if !resp.ok {
            return Err(resp.error.unwrap_or_else(|| "hold_lock failed".into()));
        }
        if app_acquired {
            return Err("app acquired lock while Termux held it".into());
        }
        let after = app_lock(root)?;
        drop(after);
        let _ = fs::remove_file(&ready);
        let _ = fs::remove_file(&release);
        Ok(json!({"app_acquired_while_held": app_acquired, "app_reacquired_after_release": true}))
    });

    add_check(&mut checks, "lock_holder_death_releases", || {
        let ready_rel = format!("{}/termux-death-ready", work_rel(&work));
        let ready = root.join(&ready_rel);
        client.call(
            "spawn_lock_death",
            json!({"ready_rel": ready_rel, "hold_ms": 1500}),
            Duration::from_secs(10),
        )?;
        if !wait_for_file(&ready, Duration::from_secs(10)) {
            return Err("lock death child never signaled ready".into());
        }
        let during = app_try_lock(root)?;
        if during {
            return Err("app acquired lock while child held it".into());
        }
        let start = Instant::now();
        let mut after = false;
        while start.elapsed() < Duration::from_secs(10) {
            if app_try_lock(root)? {
                after = true;
                break;
            }
            sleep_ms(100);
        }
        if !after {
            return Err("lock was not released after holder died".into());
        }
        Ok(json!({"acquired_during": during, "acquired_after_death": after}))
    });

    add_check(&mut checks, "atomic_replace_with_peer_reader", || {
        let dir = work.join("atomic-app-writer");
        fs::create_dir_all(&dir).map_err(|e| ctx("create atomic dir", e))?;
        let target = dir.join("library.json");
        write_envelope_atomic(&target, 0, 4096, None)?;
        let ready_rel = format!("{}/reader-ready", work_rel(&work));
        let stop_rel = format!("{}/reader-stop", work_rel(&work));
        let target_rel = work_rel(&target);
        let id = client.send(
            "replace_reader",
            json!({"target_rel": target_rel, "ready_rel": ready_rel, "stop_rel": stop_rel, "timeout_ms": 30_000}),
        )?;
        if !wait_for_file(&root.join(&ready_rel), Duration::from_secs(10)) {
            return Err("peer reader did not signal ready".into());
        }
        for generation in 1..=100u64 {
            let size = if generation % 7 == 0 { 262_144 } else { 4096 };
            write_envelope_atomic(&target, generation, size, None)?;
        }
        atomic_write(&root.join(&stop_rel), b"stop", None)?;
        let resp = client.wait(id, Duration::from_secs(20))?;
        if !resp.ok {
            return Err(resp.error.unwrap_or_else(|| "replace_reader failed".into()));
        }
        let _ = fs::remove_file(root.join(&ready_rel));
        let _ = fs::remove_file(root.join(&stop_rel));
        let bad = resp.result["bad"].as_u64().unwrap_or(1);
        let reads = resp.result["reads"].as_u64().unwrap_or(0);
        if bad > 0 || reads == 0 {
            return Err(format!("reader saw invalid content: {resp:?}"));
        }
        Ok(json!({"reads": reads, "bad": bad, "writes": 100}))
    });

    add_check(&mut checks, "atomic_replace_with_peer_writer", || {
        let dir = work.join("atomic-peer-writer");
        fs::create_dir_all(&dir).map_err(|e| ctx("create atomic peer dir", e))?;
        let target = dir.join("library.json");
        write_envelope_atomic(&target, 0, 4096, None)?;
        let ready_rel = format!("{}/writer-ready", work_rel(&work));
        let done_rel = format!("{}/writer-done", work_rel(&work));
        let target_rel = work_rel(&target);
        let id = client.send(
            "replace_writer",
            json!({"target_rel": target_rel, "ready_rel": ready_rel, "done_rel": done_rel, "iterations": 75, "size": 65_536}),
        )?;
        if !wait_for_file(&root.join(&ready_rel), Duration::from_secs(10)) {
            return Err("peer writer did not signal ready".into());
        }
        let mut reads = 0u64;
        let mut bad = 0u64;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(20) && !root.join(&done_rel).exists() {
            match read_envelope(&target) {
                Ok(_) => reads += 1,
                Err(_) => bad += 1,
            }
        }
        let resp = client.wait(id, Duration::from_secs(20))?;
        if !resp.ok {
            return Err(resp.error.unwrap_or_else(|| "replace_writer failed".into()));
        }
        let _ = fs::remove_file(root.join(&ready_rel));
        let _ = fs::remove_file(root.join(&done_rel));
        if bad > 0 || reads == 0 {
            return Err(format!("app reader saw invalid content: reads={reads} bad={bad}"));
        }
        Ok(json!({"reads": reads, "bad": bad, "writes": resp.result["writes"]}))
    });

    add_check(&mut checks, "atomic_replace_failpoints", || {
        let dir = work.join("atomic-failpoints");
        fs::create_dir_all(&dir).map_err(|e| ctx("create atomic failpoint dir", e))?;
        let target = dir.join("library.json");
        write_envelope_atomic(&target, 0, 2048, None)?;
        let mut results = Vec::new();
        let mut generation = 1u64;
        for point in ["tmp_written", "tmp_synced", "renamed"] {
            let target_rel = work_rel(&target);
            let resp = client.call(
                "atomic_failpoint",
                json!({"target_rel": target_rel, "point": point, "generation": generation, "size": 2048}),
                Duration::from_secs(10),
            )?;
            let env = read_envelope(&target)?;
            let expected_new = point == "renamed";
            if expected_new {
                if env.generation != generation {
                    return Err(format!("{point}: target not new generation, got {}", env.generation));
                }
            } else if env.generation != 0 {
                return Err(format!("{point}: target changed before rename, got {}", env.generation));
            }
            results.push(json!({
                "point": point,
                "exit_code": resp["exit_code"],
                "target_generation": env.generation,
                "temps_left": list_temps(&dir)?,
            }));
            for tmp in list_temps(&dir)? {
                let _ = fs::remove_file(dir.join(tmp));
            }
            generation += 1;
            write_envelope_atomic(&target, 0, 2048, None)?;
        }
        Ok(json!({"cases": results}))
    });

    add_check(&mut checks, "no_replace_and_fsync_app", || {
        let dir = work.join("placement-app");
        fs::create_dir_all(&dir).map_err(|e| ctx("create app placement dir", e))?;
        let placement = probe_no_replace(&dir)?;
        let fsync = probe_fsync(&dir)?;
        Ok(json!({"placement": placement, "fsync": fsync}))
    });

    add_check(&mut checks, "no_replace_and_fsync_termux", || {
        let dir = workspace_peer_dir(&work, "placement-termux")?;
        let placement = client.call(
            "no_replace_probe",
            json!({"dir_rel": work_rel(&dir)}),
            Duration::from_secs(10),
        )?;
        let fsync = client.call(
            "fsync_probe",
            json!({"dir_rel": work_rel(&dir)}),
            Duration::from_secs(10),
        )?;
        Ok(json!({"placement": placement, "fsync": fsync}))
    });

    add_check(&mut checks, "portable_journal_move_and_handoff", || {
        let journal = work.join("handoff/entries.jsonl");
        let lock = root.join("Sift/.sift/lock");
        let mut j = Journal::open(&journal)?;
        let op = unique_id("app");
        j.append(&op, "intent", Some("app-i".into()), json!({"op": "synthetic"}))?;
        j.append(&op, "result", Some("app-i".into()), json!({"status": "ok"}))?;
        drop(j);
        let app_summary = append_synthetic(&lock, &journal, 50, "app-handoff")?;
        let peer_summary = client.call(
            "append_synthetic",
            json!({"journal_rel": work_rel(&journal), "count": 50, "prefix": "termux-handoff"}),
            Duration::from_secs(20),
        )?;
        let validation = validate_journal(&journal)?;
        if validation.torn_bytes != 0 {
            return Err(format!("journal has tore bytes: {}", validation.torn_bytes));
        }
        if validation.last_seq != validation.records.len() as u64 {
            return Err("journal sequence not contiguous".into());
        }
        let expected = 2 + 50 * 2 + 50 * 2;
        if validation.records.len() != expected {
            return Err(format!("expected {expected} records, got {}", validation.records.len()));
        }
        Ok(json!({
            "app_summary": app_summary,
            "peer_summary": peer_summary,
            "records": validation.records.len(),
            "last_seq": validation.last_seq,
        }))
    });

    add_check(&mut checks, "journal_crash_recovery", || {
        let points = [
            "mid_intent",
            "after_intent_sync_before_mutation",
            "after_mutation_before_result",
            "after_result",
            "partial_destination",
        ];
        let mut cases = Vec::new();
        for point in points {
            let case_root = work.join(format!("journal-fail-{point}"));
            fs::create_dir_all(&case_root).map_err(|e| ctx("create journal fail root", e))?;
            let root_rel = work_rel(&case_root);
            let resp = client.call(
                "journal_failpoint",
                json!({"root_rel": root_rel, "point": point}),
                Duration::from_secs(10),
            )?;
            let journal_path = case_root.join("fixtures/journal/entries.jsonl");
            let reconcile = reconcile_journal(&journal_path, &case_root)?;
            let src_exists = case_root.join("fixtures/media/src.jpg").is_file();
            let dst_exists = case_root.join("fixtures/media/dst.jpg").is_file();
            let settled = reconcile["settled"].as_array().cloned().unwrap_or_default();
            let status = settled
                .first()
                .and_then(|v| v["status"].as_str())
                .unwrap_or("none")
                .to_string();
            let pass = match point {
                "mid_intent" => reconcile["torn_bytes_repaired"].as_u64().unwrap_or(0) > 0 && src_exists && !dst_exists,
                "after_intent_sync_before_mutation" => status == "failed_source_kept" && src_exists && !dst_exists,
                "after_mutation_before_result" => status == "ok_recovered" && !src_exists && dst_exists,
                "after_result" => settled.is_empty() && !src_exists && dst_exists,
                "partial_destination" => status == "conflict_content_changed" && src_exists && dst_exists,
                _ => false,
            };
            cases.push(json!({
                "point": point,
                "exit_code": resp["exit_code"],
                "reconcile": reconcile,
                "src_exists": src_exists,
                "dst_exists": dst_exists,
                "expected_status": status,
                "pass": pass,
            }));
            if !pass {
                return Err(format!("journal failpoint {point} did not recover as expected"));
            }
        }
        Ok(json!({"cases": cases}))
    });

    add_check(&mut checks, "journal_corrupt_middle_rejected_and_torn_tail_repaired", || {
        let dir = work.join("journal-integrity");
        fs::create_dir_all(&dir).map_err(|e| ctx("create journal integrity dir", e))?;
        let good = dir.join("good.jsonl");
        let mut j = Journal::open(&good)?;
        for i in 0..3 {
            j.append(&format!("op-{i}"), "intent", Some(format!("i-{i}")), json!({"n": i}))?;
        }
        drop(j);
        let bad = dir.join("middle.jsonl");
        fs::copy(&good, &bad).map_err(|e| ctx("copy journal", e))?;
        corrupt_middle_line(&bad)?;
        let middle_rejected = validate_journal(&bad).is_err();
        if !middle_rejected {
            return Err("corrupt middle line was accepted".into());
        }
        let tail = dir.join("tail.jsonl");
        fs::copy(&good, &tail).map_err(|e| ctx("copy journal tail", e))?;
        {
            let mut f = fs::OpenOptions::new()
                .append(true)
                .open(&tail)
                .map_err(|e| ctx("open tail journal", e))?;
            f.write_all(b"{\"seq\":4,\"op_id\":\"torn\"")
                .map_err(|e| ctx("write torn tail", e))?;
        }
        let repaired = Journal::open(&tail)?;
        let validation = validate_journal(&tail)?;
        if repaired.last_seq() != 3 || validation.records.len() != 3 || validation.torn_bytes != 0 {
            return Err("torn tail was not repaired to 3 valid records".into());
        }
        let complete_bad_checksum = dir.join("badchecksum.jsonl");
        fs::copy(&good, &complete_bad_checksum).map_err(|e| ctx("copy checksum journal", e))?;
        {
            let mut f = fs::OpenOptions::new()
                .append(true)
                .open(&complete_bad_checksum)
                .map_err(|e| ctx("open checksum journal", e))?;
            let rec = JournalRecord::new(4, "bad", "intent", None, json!({}))?;
            let mut value = serde_json::to_value(&rec).map_err(|e| ctx("to value", e))?;
            value["checksum"] = json!("blake3:bad");
            let line = format!("{}\n", serde_json::to_string(&value).map_err(|e| ctx("to line", e))?);
            f.write_all(line.as_bytes()).map_err(|e| ctx("write bad checksum tail", e))?;
        }
        let repaired_bad = Journal::open(&complete_bad_checksum)?;
        if repaired_bad.last_seq() != 3 {
            return Err("bad-checksum final record was not treated as torn".into());
        }
        Ok(json!({
            "corrupt_middle_rejected": middle_rejected,
            "torn_tail_repaired_to": repaired.last_seq(),
            "bad_checksum_tail_repaired_to": repaired_bad.last_seq(),
        }))
    });

    add_check(&mut checks, "sqlite_cache_rebuild_and_authority_survives", || {
        let journal = work.join("handoff/entries.jsonl");
        let cache = work.join("cache/rebuild.sqlite");
        let before = validate_journal(&journal)?;
        let rebuilt = sqlite::rebuild_from_journal(&cache, &journal, "proof-library")?;
        let checked = sqlite::check(&cache)?;
        if checked["integrity"] != "ok" || checked["journal_mode"] != "delete" {
            return Err(format!("rebuilt cache not clean: {checked}"));
        }
        sqlite::remove_cache_files(&cache)?;
        let after_delete = validate_journal(&journal)?;
        if after_delete.records.len() != before.records.len() {
            return Err("journal changed after cache deletion".into());
        }
        let rebuilt_again = sqlite::rebuild_from_journal(&cache, &journal, "proof-library")?;
        let matches = sqlite::cache_matches(&cache, "proof-library", after_delete.last_seq)?;
        let mismatch = sqlite::cache_matches(&cache, "other-library", after_delete.last_seq)?;
        if !matches || mismatch {
            return Err("cache match checks failed".into());
        }
        Ok(json!({
            "rebuilt": rebuilt,
            "checked": checked,
            "rebuilt_again": rebuilt_again,
            "cache_matches": matches,
            "different_library_matches": mismatch,
            "journal_records_after_cache_delete": after_delete.records.len(),
        }))
    });

    add_check(&mut checks, "sqlite_shared_bench_app_and_peer", || {
        let db = root.join("Sift/.sift/catalog-proof.sqlite");
        let db_rel = work_rel(&db);
        let app_10k = sqlite::bench(&db, 10_000, "proof-shared")?;
        let peer_10k = client.call(
            "sqlite_bench",
            json!({"db_rel": db_rel, "rows": 10_000, "library_id": "proof-shared"}),
            Duration::from_secs(60),
        )?;
        let app_50k = sqlite::bench(&db, 50_000, "proof-shared")?;
        let peer_50k = client.call(
            "sqlite_bench",
            json!({"db_rel": db_rel, "rows": 50_000, "library_id": "proof-shared"}),
            Duration::from_secs(120),
        )?;
        let checked = sqlite::check(&db)?;
        for bench in [&app_10k, &peer_10k, &app_50k, &peer_50k] {
            if bench["integrity"] != "ok" || bench["journal_mode"] != "delete" || bench["wal_file_present"] == true {
                return Err(format!("shared sqlite bench failed invariants: {bench}"));
            }
        }
        Ok(json!({
            "app_10k": app_10k,
            "peer_10k": peer_10k,
            "app_50k": app_50k,
            "peer_50k": peer_50k,
            "final_check": checked,
        }))
    });

    add_check(&mut checks, "sqlite_local_bench_app_and_peer", || {
        let app_10k = sqlite::bench(&local_cache.join("app-local-10k.sqlite"), 10_000, "proof-local")?;
        let peer_10k = client.call(
            "sqlite_bench_local",
            json!({"rows": 10_000}),
            Duration::from_secs(60),
        )?;
        let app_50k = sqlite::bench(&local_cache.join("app-local-50k.sqlite"), 50_000, "proof-local")?;
        let peer_50k = client.call(
            "sqlite_bench_local",
            json!({"rows": 50_000}),
            Duration::from_secs(120),
        )?;
        Ok(json!({
            "app_10k": app_10k,
            "peer_10k": peer_10k,
            "app_50k": app_50k,
            "peer_50k": peer_50k,
        }))
    });

    add_check(&mut checks, "sqlite_shared_crash_recovery", || {
        let db = root.join("Sift/.sift/catalog-crash.sqlite");
        let db_rel = work_rel(&db);
        let crashed = client.call(
            "sqlite_crash",
            json!({"db_rel": db_rel, "rows": 1000}),
            Duration::from_secs(30),
        )?;
        let checked = sqlite::check(&db)?;
        if checked["integrity"] != "ok" || checked["rows"] != 1000 || checked["journal_mode"] != "delete" {
            return Err(format!("shared cache crash recovery failed: {checked}"));
        }
        sqlite::remove_cache_files(&db)?;
        Ok(json!({"crashed": crashed, "checked": checked, "cache_rebuildable": true}))
    });

    // Host-driven app-local SQLite crash and app journal failpoints are separate
    // Activity modes. A session cannot kill its own process and keep a report.
    checks.push(json!({
        "id": "sqlite_app_local_crash_host_mode",
        "status": "pending",
        "details": {
            "activity_extra": "mode=sqlitecrash",
            "cache_path_extra": "local_cache",
        },
    }));

    let failed_checks = checks.iter().filter(|c| c["status"] == "fail").count();
    let pending_checks = checks.iter().filter(|c| c["status"] == "pending").count();
    let session_status = if failed_checks > 0 {
        "fail"
    } else if pending_checks > 0 {
        "incomplete"
    } else {
        "pass"
    };
    let _ = client.call("shutdown", json!({}), Duration::from_secs(5));
    let report = json!({
        "schema_version": 1,
        "surface": "app",
        "session_status": session_status,
        "started_unix_ms": started,
        "finished_unix_ms": unix_ms(),
        "root": root,
        "local_cache": local_cache,
        "metadata": metadata(),
        "device": device,
        "checks": checks,
        "failed_checks": failed_checks,
        "gate_claim": false,
        "note": "Raw storage session result. G-STORAGE needs the dated report and device/host crash procedures.",
    });
    write_json_atomic(result_path, &report)?;
    Ok(report)
}

fn workspace_peer_dir(work: &Path, name: &str) -> PResult<PathBuf> {
    let dir = work.join(name);
    fs::create_dir_all(&dir).map_err(|e| ctx(&format!("create {}", dir.display()), e))?;
    Ok(dir)
}

pub fn write_failpoint_result(
    result_path: &Path,
    surface: &str,
    point: &str,
    root: &Path,
    local_cache: &Path,
    exit_code: Option<i32>,
) -> PResult<Value> {
    let value = json!({
        "schema_version": 1,
        "surface": surface,
        "kind": "failpoint",
        "point": point,
        "root": root,
        "local_cache": local_cache,
        "exit_code": exit_code,
        "finished_unix_ms": unix_ms(),
    });
    write_json_atomic(result_path, &value)?;
    Ok(value)
}

pub fn create_fixture_root(root: &Path) -> PResult<()> {
    fs::create_dir_all(root).map_err(|e| ctx("create fixture root", e))?;
    atomic_write(&root.join(MARKER), b"sift storage proof fixture\n", None)?;
    sync_dir(root)?;
    Ok(())
}

pub fn write_app_sqlite_crash_marker(path: &Path) -> PResult<()> {
    write_json_atomic(
        path,
        &json!({"kind": "sqlite_crash_started", "unix_ms": unix_ms()}),
    )
}
