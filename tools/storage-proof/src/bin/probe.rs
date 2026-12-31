use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use storage_probe::session::{
    create_fixture_root, metadata, run_peer, run_session, write_failpoint_result,
};
use storage_probe::{
    FileLock, PResult, atomic_write, failpoint_journal, probe_fsync, probe_no_replace,
    read_envelope, reconcile_journal, sleep_ms, sqlite, validate_journal, write_envelope_atomic,
};

struct Parsed {
    opts: HashMap<String, String>,
    flags: HashMap<String, bool>,
}

impl Parsed {
    fn parse(args: &[String]) -> PResult<Self> {
        let mut opts = HashMap::new();
        let mut flags = HashMap::new();
        let mut i = 0;
        while i < args.len() {
            let arg = &args[i];
            if !arg.starts_with("--") {
                return Err(format!("unexpected argument: {arg}"));
            }
            let key = arg.trim_start_matches("--").to_string();
            if i + 1 < args.len() && !args[i + 1].starts_with("--") {
                opts.insert(key, args[i + 1].clone());
                i += 2;
            } else {
                flags.insert(key, true);
                i += 1;
            }
        }
        Ok(Self { opts, flags })
    }

    fn req(&self, key: &str) -> PResult<String> {
        self.opts
            .get(key)
            .cloned()
            .ok_or_else(|| format!("missing --{key}"))
    }

    fn opt(&self, key: &str) -> Option<String> {
        self.opts.get(key).cloned()
    }

    fn flag(&self, key: &str) -> bool {
        self.flags.contains_key(key)
    }

    fn u64(&self, key: &str, default: u64) -> PResult<u64> {
        match self.opts.get(key) {
            Some(v) => v.parse::<u64>().map_err(|_| format!("invalid --{key}: {v}")),
            None => Ok(default),
        }
    }
}

fn print_json(value: &Value) -> PResult<()> {
    println!(
        "{}",
        serde_json::to_string_pretty(value).map_err(|e| format!("serialize output: {e}"))?
    );
    Ok(())
}

fn run() -> PResult<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().cloned() else {
        return Err("usage: probe <init-root|peer|session|self-pair|lock-hold|lock-try|failpoint-journal|failpoint-atomic|sqlite-crash|metadata|no-replace|fsync|sqlite-bench> ...".into());
    };
    let parsed = Parsed::parse(&args[1..])?;
    match cmd.as_str() {
        "init-root" => {
            let root = PathBuf::from(parsed.req("root")?);
            create_fixture_root(&root)?;
            print_json(&json!({"root": root, "marker": ".sift-storage-proof"}))
        }
        "metadata" => print_json(&metadata()),
        "peer" => {
            let root = PathBuf::from(parsed.req("root")?);
            let local_cache = PathBuf::from(
                parsed
                    .opt("local-cache")
                    .unwrap_or_else(|| format!("{}/.cache/sift-storage-proof", std::env::var("HOME").unwrap_or_else(|_| ".".into()))),
            );
            let result = parsed
                .opt("result")
                .map(PathBuf::from)
                .unwrap_or_else(|| root.join("results/termux-peer.json"));
            if let Some(parent) = result.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("create result dir: {e}"))?;
            }
            let timeout = Duration::from_secs(parsed.u64("timeout-sec", 600)?);
            let bin = parsed.opt("spawn-bin").map(PathBuf::from);
            let report = run_peer(&root, &local_cache, &result, timeout, bin)?;
            print_json(&report)
        }
        "session" => {
            let root = PathBuf::from(parsed.req("root")?);
            let local_cache = PathBuf::from(parsed.req("local-cache")?);
            let result = PathBuf::from(parsed.req("result")?);
            let timeout = Duration::from_secs(parsed.u64("peer-wait-sec", 300)?);
            let report = run_session(
                &root,
                &result,
                &local_cache,
                json!({"surface": "host"}),
                timeout,
            )?;
            print_json(&report)
        }
        "self-pair" => {
            let root = PathBuf::from(parsed.req("root")?);
            let local_cache = PathBuf::from(parsed.req("local-cache")?);
            let result = PathBuf::from(parsed.req("result")?);
            let peer_result = result
                .parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .join("peer-session.json");
            if let Some(parent) = result.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("create result dir: {e}"))?;
            }
            let root2 = root.clone();
            let cache2 = local_cache.clone();
            let peer_result2 = peer_result.clone();
            let bin = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
            let peer = std::thread::spawn(move || {
                run_peer(
                    &root2,
                    &cache2,
                    &peer_result2,
                    Duration::from_secs(600),
                    Some(bin),
                )
            });
            let report = run_session(
                &root,
                &result,
                &local_cache,
                json!({"surface": "host-self-pair"}),
                Duration::from_secs(30),
            )?;
            let peer_report = peer
                .join()
                .map_err(|_| "peer thread panicked".to_string())??;
            print_json(&json!({
                "session": report,
                "peer": peer_report,
            }))
        }
        "lock-hold" => {
            let lock_path = PathBuf::from(parsed.req("lock")?);
            let ready = PathBuf::from(parsed.req("ready")?);
            let ms = parsed.u64("ms", 1000)?;
            let _lock = FileLock::acquire(&lock_path)?;
            atomic_write(&ready, b"ready", None)?;
            sleep_ms(ms);
            if parsed.flag("crash") {
                storage_probe::exit_now(0);
            }
            print_json(&json!({"acquired": true, "held_ms": ms}))
        }
        "lock-try" => {
            let lock_path = PathBuf::from(parsed.req("lock")?);
            let lock = FileLock::try_acquire(&lock_path)?;
            let acquired = lock.is_some();
            drop(lock);
            print_json(&json!({"acquired": acquired}))
        }
        "failpoint-journal" => {
            let root = PathBuf::from(parsed.req("root")?);
            let point = parsed.req("point")?;
            failpoint_journal(&root, &point)?;
            Err(format!("failpoint {point} did not interrupt the process"))
        }
        "failpoint-atomic" => {
            let path = PathBuf::from(parsed.req("path")?);
            let point = parsed.req("point")?;
            let generation = parsed.u64("generation", 1)?;
            let size = parsed.u64("size", 4096)? as usize;
            write_envelope_atomic(&path, generation, size, Some(&point))?;
            Err(format!("failpoint {point} did not interrupt the process"))
        }
        "sqlite-crash" => {
            let path = PathBuf::from(parsed.req("path")?);
            let rows = parsed.u64("rows", 1000)? as usize;
            sqlite::crash_inside(&path, rows)?;
            Err("sqlite crash did not exit process".into())
        }
        "sqlite-bench" => {
            let path = PathBuf::from(parsed.req("path")?);
            let rows = parsed.u64("rows", 10_000)? as usize;
            let report = sqlite::bench(&path, rows, "proof")?;
            print_json(&report)
        }
        "no-replace" => {
            let dir = PathBuf::from(parsed.req("dir")?);
            print_json(&probe_no_replace(&dir)?)
        }
        "fsync" => {
            let dir = PathBuf::from(parsed.req("dir")?);
            print_json(&probe_fsync(&dir)?)
        }
        "reconcile" => {
            let root = PathBuf::from(parsed.req("root")?);
            let journal = PathBuf::from(
                parsed
                    .opt("journal")
                    .unwrap_or_else(|| "fixtures/journal/entries.jsonl".into()),
            );
            let journal = if journal.is_absolute() {
                journal
            } else {
                root.join(journal)
            };
            print_json(&reconcile_journal(&journal, &root)?)
        }
        "validate-journal" => {
            let path = PathBuf::from(parsed.req("path")?);
            let v = validate_journal(&path)?;
            print_json(&json!({
                "records": v.records.len(),
                "last_seq": v.last_seq,
                "valid_len": v.valid_len,
                "torn_bytes": v.torn_bytes,
            }))
        }
        "write-envelope" => {
            let path = PathBuf::from(parsed.req("path")?);
            let generation = parsed.u64("generation", 0)?;
            let size = parsed.u64("size", 4096)? as usize;
            write_envelope_atomic(&path, generation, size, None)?;
            print_json(&json!({"path": path, "generation": generation}))
        }
        "read-envelope" => {
            let path = PathBuf::from(parsed.req("path")?);
            print_json(&json!({"envelope": read_envelope(&path)?}))
        }
        "record-failpoint" => {
            let root = PathBuf::from(parsed.req("root")?);
            let local_cache = PathBuf::from(parsed.req("local-cache")?);
            let result = PathBuf::from(parsed.req("result")?);
            let surface = parsed.opt("surface").unwrap_or_else(|| "host".into());
            let point = parsed.req("point")?;
            let code = parsed.opt("exit-code").and_then(|v| v.parse::<i32>().ok());
            let value = write_failpoint_result(
                &result,
                &surface,
                &point,
                &root,
                &local_cache,
                code,
            )?;
            print_json(&value)
        }
        other => Err(format!("unknown command: {other}")),
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(2);
    }
}
