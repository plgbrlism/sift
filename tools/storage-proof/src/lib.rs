#![allow(dead_code)]

pub mod jni;
pub mod session;
pub mod sqlite;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub type PResult<T> = Result<T, String>;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn ctx<E: std::fmt::Display>(what: &str, e: E) -> String {
    format!("{what}: {e}")
}

pub fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn unique_id(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{prefix}-{}-{nanos}", std::process::id())
}

pub fn blake3_hex(bytes: &[u8]) -> String {
    format!("blake3:{}", blake3::hash(bytes).to_hex())
}

pub fn exit_now(code: i32) -> ! {
    unsafe { libc::_exit(code) }
}

fn failpoint(point: Option<&str>, name: &str) {
    if point == Some(name) {
        exit_now(86);
    }
}

pub fn tmp_path(path: &Path) -> PathBuf {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let name = format!(".sift-tmp-{}-{seq}", std::process::id());
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(name),
        _ => PathBuf::from(name),
    }
}

pub fn is_tmp_name(name: &str) -> bool {
    name.starts_with('.') && name.contains(".sift-tmp-")
}

pub fn sync_dir(path: &Path) -> PResult<()> {
    if path.as_os_str().is_empty() || !path.is_dir() {
        return Ok(());
    }
    File::open(path)
        .map_err(|e| ctx(&format!("open dir {}", path.display()), e))?
        .sync_all()
        .map_err(|e| ctx(&format!("sync dir {}", path.display()), e))
}

pub fn atomic_write(path: &Path, bytes: &[u8], point: Option<&str>) -> PResult<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| ctx(&format!("create dir {}", parent.display()), e))?;
    }
    let tmp = tmp_path(path);
    let res = (|| -> PResult<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| ctx(&format!("create {}", tmp.display()), e))?;
        f.write_all(bytes)
            .map_err(|e| ctx(&format!("write {}", tmp.display()), e))?;
        failpoint(point, "tmp_written");
        f.sync_all()
            .map_err(|e| ctx(&format!("sync {}", tmp.display()), e))?;
        drop(f);
        failpoint(point, "tmp_synced");
        fs::rename(&tmp, path)
            .map_err(|e| ctx(&format!("rename {} -> {}", tmp.display(), path.display()), e))?;
        failpoint(point, "renamed");
        if let Some(parent) = path.parent() {
            sync_dir(parent)?;
        }
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EnvelopeBody {
    generation: u64,
    payload: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    generation: u64,
    payload: String,
    checksum: String,
}

fn envelope_checksum(generation: u64, payload: &str) -> String {
    let body = EnvelopeBody {
        generation,
        payload: payload.to_string(),
    };
    blake3_hex(&serde_json::to_vec(&body).expect("envelope serializes"))
}

pub fn write_envelope_atomic(
    path: &Path,
    generation: u64,
    payload_size: usize,
    point: Option<&str>,
) -> PResult<()> {
    let mut payload = format!("generation={generation};");
    while payload.len() < payload_size {
        payload.push('x');
    }
    let env = Envelope {
        generation,
        checksum: envelope_checksum(generation, &payload),
        payload,
    };
    let bytes = serde_json::to_vec(&env).map_err(|e| ctx("serialize envelope", e))?;
    atomic_write(path, &bytes, point)
}

pub fn read_envelope(path: &Path) -> PResult<Envelope> {
    let bytes = fs::read(path).map_err(|e| ctx(&format!("read {}", path.display()), e))?;
    let env: Envelope =
        serde_json::from_slice(&bytes).map_err(|e| ctx(&format!("parse {}", path.display()), e))?;
    let expected = envelope_checksum(env.generation, &env.payload);
    if env.checksum != expected {
        return Err(format!("checksum mismatch in {}", path.display()));
    }
    Ok(env)
}

/// Lease and heartbeat for the shared-storage lock.
/// Android shared-storage FUSE returns ENOSYS for POSIX flock, so the lock is
/// an exclusive directory claim with an owner record and lease-based recovery.
pub const LOCK_LEASE_MS: u64 = 1500;
pub const LOCK_HEARTBEAT_MS: u64 = 250;

pub struct FileLock {
    path: PathBuf,
    token: String,
    stop: Arc<AtomicBool>,
    heartbeat: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for FileLock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileLock")
            .field("path", &self.path)
            .field("token", &self.token)
            .finish()
    }
}

fn lock_owner_json(token: &str, created_ms: u64, updated_ms: u64) -> String {
    let uid = unsafe { libc::getuid() };
    json!({
        "version": 1,
        "token": token,
        "pid": std::process::id(),
        "uid": uid,
        "created_ms": created_ms,
        "updated_ms": updated_ms,
    })
    .to_string()
}

fn write_lock_owner(lock_dir: &Path, body: &str) -> PResult<()> {
    let tmp = tmp_path(&lock_dir.join("owner.json"));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| ctx(&format!("create lock owner tmp {}", tmp.display()), e))?;
    let res = (|| -> PResult<()> {
        f.write_all(body.as_bytes())
            .map_err(|e| ctx(&format!("write lock owner {}", tmp.display()), e))?;
        f.sync_all()
            .map_err(|e| ctx(&format!("sync lock owner {}", tmp.display()), e))?;
        drop(f);
        fs::rename(&tmp, lock_dir.join("owner.json"))
            .map_err(|e| ctx(&format!("rename lock owner {}", tmp.display()), e))?;
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

fn lock_owner_token(lock_dir: &Path) -> Option<String> {
    let bytes = fs::read(lock_dir.join("owner.json")).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    value["token"].as_str().map(str::to_string)
}

fn lock_updated_ms(lock_dir: &Path) -> u64 {
    if let Ok(bytes) = fs::read(lock_dir.join("owner.json"))
        && let Ok(value) = serde_json::from_slice::<Value>(&bytes)
        && let Some(ms) = value["updated_ms"].as_u64()
    {
        return ms;
    }
    let Ok(meta) = fs::metadata(lock_dir) else {
        return 0;
    };
    let Ok(modified) = meta.modified() else {
        return 0;
    };
    modified
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn lock_is_stale(lock_dir: &Path) -> bool {
    let Ok(meta) = fs::metadata(lock_dir) else {
        return true;
    };
    if !meta.is_dir() {
        return true;
    }
    let updated = lock_updated_ms(lock_dir);
    unix_ms().saturating_sub(updated) > LOCK_LEASE_MS
}

fn remove_lock_path(path: &Path) -> PResult<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => {
            fs::remove_dir_all(path).map_err(|e| ctx(&format!("remove lock dir {}", path.display()), e))
        }
        Ok(_) => fs::remove_file(path).map_err(|e| ctx(&format!("remove lock file {}", path.display()), e)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(ctx(&format!("stat lock {}", path.display()), e)),
    }
}

impl FileLock {
    pub fn try_acquire(path: &Path) -> PResult<Option<Self>> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| ctx(&format!("create lock dir {}", parent.display()), e))?;
        }
        for _ in 0..16 {
            match fs::create_dir(path) {
                Ok(()) => {
                    let token = unique_id("lock");
                    let created = unix_ms();
                    let body = lock_owner_json(&token, created, created);
                    if let Err(e) = write_lock_owner(path, &body) {
                        let _ = remove_lock_path(path);
                        return Err(e);
                    }
                    let stop = Arc::new(AtomicBool::new(false));
                    let stop_thread = Arc::clone(&stop);
                    let heartbeat_path = path.to_path_buf();
                    let heartbeat_token = token.clone();
                    let heartbeat = thread::spawn(move || {
                        while !stop_thread.load(Ordering::Relaxed) {
                            sleep_ms(LOCK_HEARTBEAT_MS);
                            if stop_thread.load(Ordering::Relaxed) {
                                break;
                            }
                            let body = lock_owner_json(&heartbeat_token, created, unix_ms());
                            if write_lock_owner(&heartbeat_path, &body).is_err() {
                                break;
                            }
                        }
                    });
                    return Ok(Some(Self {
                        path: path.to_path_buf(),
                        token,
                        stop,
                        heartbeat: Some(heartbeat),
                    }));
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    if !lock_is_stale(path) {
                        return Ok(None);
                    }
                    // Move the stale claim aside first. Only one contender can
                    // rename it; the exclusive mkdir above picks the winner.
                    let stale = tmp_path(path);
                    match fs::rename(path, &stale) {
                        Ok(()) => {
                            let _ = remove_lock_path(&stale);
                        }
                        Err(_) => continue,
                    }
                }
                Err(e) => return Err(ctx(&format!("create lock dir {}", path.display()), e)),
            }
        }
        Ok(None)
    }

    pub fn acquire(path: &Path) -> PResult<Self> {
        Self::try_acquire(path)?.ok_or_else(|| "catalog_busy".to_string())
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.heartbeat.take() {
            let _ = handle.join();
        }
        if lock_owner_token(&self.path).as_deref() == Some(self.token.as_str()) {
            let _ = remove_lock_path(&self.path);
        }
    }
}

fn errno_name(e: &io::Error) -> String {
    let Some(code) = e.raw_os_error() else {
        return e.kind().to_string();
    };
    match code {
        libc::EEXIST => "EEXIST".into(),
        libc::EINVAL => "EINVAL".into(),
        libc::ENOSYS => "ENOSYS".into(),
        libc::EOPNOTSUPP => "EOPNOTSUPP".into(),
        libc::EXDEV => "EXDEV".into(),
        libc::EACCES => "EACCES".into(),
        libc::EPERM => "EPERM".into(),
        libc::ENOENT => "ENOENT".into(),
        libc::ENOSPC => "ENOSPC".into(),
        libc::EIO => "EIO".into(),
        _ => format!("errno:{code}"),
    }
}

fn unsupported_placement(e: &io::Error) -> bool {
    matches!(
        e.raw_os_error(),
        Some(libc::EINVAL | libc::ENOSYS | libc::EOPNOTSUPP | libc::EPERM)
    )
}

#[cfg(any(target_os = "android", target_os = "linux"))]
fn rename_noreplace(src: &Path, dst: &Path) -> io::Result<()> {
    let csrc = CString::new(src.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))?;
    let cdst = CString::new(dst.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))?;
    let rc = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            csrc.as_ptr(),
            libc::AT_FDCWD,
            cdst.as_ptr(),
            libc::RENAME_NOREPLACE as libc::c_uint,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(any(target_os = "android", target_os = "linux")))]
fn rename_noreplace(_src: &Path, _dst: &Path) -> io::Result<()> {
    Err(io::Error::from_raw_os_error(libc::ENOSYS))
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlacementMethod {
    RenameNoReplace,
    HardLinkUnlink,
    ExclusiveCopy,
}

fn copy_create_exclusive(src: &Path, dst: &Path) -> PResult<()> {
    let mut input = File::open(src).map_err(|e| ctx(&format!("open {}", src.display()), e))?;
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dst)
        .map_err(|e| ctx(&format!("create {}", dst.display()), e))?;
    let res = (|| -> PResult<()> {
        io::copy(&mut input, &mut out).map_err(|e| ctx("copy", e))?;
        out.sync_all().map_err(|e| ctx("sync destination", e))
    })();
    if let Err(e) = res {
        drop(out);
        let _ = fs::remove_file(dst);
        return Err(e);
    }
    Ok(())
}

pub fn move_no_replace(src: &Path, dst: &Path) -> PResult<PlacementMethod> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| ctx(&format!("create dir {}", parent.display()), e))?;
    }
    let src_parent = src.parent().map(Path::to_path_buf);
    match rename_noreplace(src, dst) {
        Ok(()) => {
            sync_dir(dst.parent().unwrap_or(Path::new(".")))?;
            if let Some(parent) = &src_parent {
                sync_dir(parent)?;
            }
            return Ok(PlacementMethod::RenameNoReplace);
        }
        Err(e) if e.raw_os_error() == Some(libc::EEXIST) => {
            return Err(format!("conflict: destination exists: {}", dst.display()));
        }
        Err(e) if unsupported_placement(&e) => {}
        Err(e) => return Err(ctx(&format!("rename {} -> {}", src.display(), dst.display()), e)),
    }
    match fs::hard_link(src, dst) {
        Ok(()) => {
            sync_dir(dst.parent().unwrap_or(Path::new(".")))?;
            fs::remove_file(src).map_err(|e| ctx(&format!("remove {}", src.display()), e))?;
            if let Some(parent) = &src_parent {
                sync_dir(parent)?;
            }
            return Ok(PlacementMethod::HardLinkUnlink);
        }
        Err(e) if e.raw_os_error() == Some(libc::EEXIST) => {
            return Err(format!("conflict: destination exists: {}", dst.display()));
        }
        Err(_) => {}
    }
    copy_create_exclusive(src, dst)?;
    sync_dir(dst.parent().unwrap_or(Path::new(".")))?;
    if let Err(e) = fs::remove_file(src) {
        let _ = fs::remove_file(dst);
        return Err(ctx(&format!("remove {}", src.display()), e));
    }
    if let Some(parent) = &src_parent {
        sync_dir(parent)?;
    }
    Ok(PlacementMethod::ExclusiveCopy)
}

pub fn probe_no_replace(dir: &Path) -> PResult<Value> {
    fs::create_dir_all(dir).map_err(|e| ctx("create probe dir", e))?;
    let tag = unique_id("nr");
    let src = dir.join(format!("{tag}-src.bin"));
    let dst = dir.join(format!("{tag}-dst.bin"));
    fs::write(&src, b"rename-noreplace").map_err(|e| ctx("write src", e))?;
    let rename_result = match rename_noreplace(&src, &dst) {
        Ok(()) => json!({"supported": true, "errno": null}),
        Err(e) => json!({"supported": false, "errno": errno_name(&e)}),
    };
    let _ = fs::remove_file(&src);
    let _ = fs::remove_file(&dst);

    let src2 = dir.join(format!("{tag}-src2.bin"));
    let dst2 = dir.join(format!("{tag}-dst2.bin"));
    fs::write(&src2, b"hardlink").map_err(|e| ctx("write src2", e))?;
    let hardlink_result = match fs::hard_link(&src2, &dst2) {
        Ok(()) => json!({"supported": true, "errno": null}),
        Err(e) => json!({"supported": false, "errno": errno_name(&e)}),
    };
    let _ = fs::remove_file(&src2);
    let _ = fs::remove_file(&dst2);

    let dst3 = dir.join(format!("{tag}-exclusive.bin"));
    let exclusive_result = match OpenOptions::new().write(true).create_new(true).open(&dst3) {
        Ok(_) => json!({"supported": true, "errno": null}),
        Err(e) => json!({"supported": false, "errno": errno_name(&e)}),
    };
    let _ = fs::remove_file(&dst3);

    Ok(json!({
        "rename_noreplace": rename_result,
        "hard_link": hardlink_result,
        "exclusive_create": exclusive_result,
    }))
}

pub fn probe_fsync(dir: &Path) -> PResult<Value> {
    fs::create_dir_all(dir).map_err(|e| ctx("create fsync dir", e))?;
    let file = dir.join(format!("{}-fsync.bin", unique_id("sync")));
    let file_result = (|| -> PResult<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)
            .map_err(|e| ctx("create fsync file", e))?;
        f.write_all(&vec![0x5a; 64 * 1024])
            .map_err(|e| ctx("write fsync file", e))?;
        f.sync_all().map_err(|e| ctx("sync fsync file", e))
    })();
    let file_report = match &file_result {
        Ok(()) => json!({"ok": true, "error": null}),
        Err(e) => json!({"ok": false, "error": e}),
    };
    let _ = fs::remove_file(&file);
    let dir_report = match sync_dir(dir) {
        Ok(()) => json!({"ok": true, "error": null}),
        Err(e) => json!({"ok": false, "error": e}),
    };
    Ok(json!({"file_fsync": file_report, "dir_fsync": dir_report}))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JournalRecord {
    pub seq: u64,
    pub op_id: String,
    pub kind: String,
    pub item_id: Option<String>,
    pub payload: Value,
    pub checksum: String,
}

#[derive(Serialize)]
struct JournalBody<'a> {
    seq: u64,
    op_id: &'a str,
    kind: &'a str,
    item_id: &'a Option<String>,
    payload: &'a Value,
}

fn journal_checksum(
    seq: u64,
    op_id: &str,
    kind: &str,
    item_id: &Option<String>,
    payload: &Value,
) -> PResult<String> {
    let body = JournalBody {
        seq,
        op_id,
        kind,
        item_id,
        payload,
    };
    let bytes = serde_json::to_vec(&body).map_err(|e| ctx("serialize journal body", e))?;
    Ok(blake3_hex(&bytes))
}

impl JournalRecord {
    pub fn new(
        seq: u64,
        op_id: &str,
        kind: &str,
        item_id: Option<String>,
        payload: Value,
    ) -> PResult<Self> {
        let checksum = journal_checksum(seq, op_id, kind, &item_id, &payload)?;
        Ok(Self {
            seq,
            op_id: op_id.to_string(),
            kind: kind.to_string(),
            item_id,
            payload,
            checksum,
        })
    }

    fn parse_line(line: &[u8]) -> PResult<Self> {
        let rec: Self = serde_json::from_slice(line).map_err(|e| ctx("parse journal record", e))?;
        let expected = journal_checksum(rec.seq, &rec.op_id, &rec.kind, &rec.item_id, &rec.payload)?;
        if rec.checksum != expected {
            return Err("journal checksum mismatch".into());
        }
        Ok(rec)
    }
}

#[derive(Debug)]
pub struct JournalValidation {
    pub records: Vec<JournalRecord>,
    pub last_seq: u64,
    pub valid_len: u64,
    pub torn_bytes: u64,
}

fn validate_journal_bytes(bytes: &[u8]) -> PResult<JournalValidation> {
    let mut records = Vec::new();
    let mut offset = 0usize;
    let mut last_seq = 0u64;
    while offset < bytes.len() {
        let Some(rel) = bytes[offset..].iter().position(|b| *b == b'\n') else {
            return Ok(JournalValidation {
                records,
                last_seq,
                valid_len: offset as u64,
                torn_bytes: (bytes.len() - offset) as u64,
            });
        };
        let end = offset + rel;
        let is_last = end + 1 == bytes.len();
        let line = &bytes[offset..end];
        let parsed = match JournalRecord::parse_line(line) {
            Ok(rec) => rec,
            Err(e) => {
                if is_last {
                    return Ok(JournalValidation {
                        records,
                        last_seq,
                        valid_len: offset as u64,
                        torn_bytes: (bytes.len() - offset) as u64,
                    });
                }
                return Err(format!("integrity error at byte {offset}: {e}"));
            }
        };
        let expected = last_seq + 1;
        if parsed.seq != expected {
            return Err(format!(
                "integrity error at byte {offset}: sequence {}, expected {expected}",
                parsed.seq
            ));
        }
        last_seq = parsed.seq;
        records.push(parsed);
        offset = end + 1;
    }
    Ok(JournalValidation {
        records,
        last_seq,
        valid_len: offset as u64,
        torn_bytes: 0,
    })
}

pub fn validate_journal(path: &Path) -> PResult<JournalValidation> {
    let bytes = fs::read(path).map_err(|e| ctx(&format!("read {}", path.display()), e))?;
    validate_journal_bytes(&bytes)
}

pub struct Journal {
    path: PathBuf,
    last_seq: u64,
}

impl Journal {
    pub fn open(path: &Path) -> PResult<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| ctx(&format!("create journal dir {}", parent.display()), e))?;
        }
        let existed = path.exists();
        if !existed {
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .map_err(|e| ctx(&format!("create journal {}", path.display()), e))?;
            sync_dir(path.parent().unwrap_or(Path::new(".")))?;
        }
        let validation = validate_journal(path)?;
        if validation.torn_bytes > 0 {
            let file = OpenOptions::new()
                .write(true)
                .open(path)
                .map_err(|e| ctx(&format!("open journal for repair {}", path.display()), e))?;
            file.set_len(validation.valid_len)
                .map_err(|e| ctx("truncate torn journal tail", e))?;
            file.sync_all().map_err(|e| ctx("sync repaired journal", e))?;
            sync_dir(path.parent().unwrap_or(Path::new(".")))?;
        }
        Ok(Self {
            path: path.to_path_buf(),
            last_seq: validation.last_seq,
        })
    }

    pub fn last_seq(&self) -> u64 {
        self.last_seq
    }

    pub fn append(
        &mut self,
        op_id: &str,
        kind: &str,
        item_id: Option<String>,
        payload: Value,
    ) -> PResult<JournalRecord> {
        let rec = JournalRecord::new(self.last_seq + 1, op_id, kind, item_id, payload)?;
        let mut line = serde_json::to_vec(&rec).map_err(|e| ctx("serialize record", e))?;
        line.push(b'\n');
        let mut file = OpenOptions::new()
            .append(true)
            .open(&self.path)
            .map_err(|e| ctx(&format!("open journal {}", self.path.display()), e))?;
        file.write_all(&line).map_err(|e| ctx("append journal", e))?;
        file.sync_all().map_err(|e| ctx("sync journal", e))?;
        self.last_seq = rec.seq;
        Ok(rec)
    }
}

pub fn safe_join(root: &Path, rel: &str) -> PResult<PathBuf> {
    let p = Path::new(rel);
    if p.is_absolute() {
        return Err(format!("path is not library-relative: {rel}"));
    }
    for c in p.components() {
        match c {
            Component::Normal(_) => {}
            _ => return Err(format!("unsafe path component in {rel}")),
        }
    }
    Ok(root.join(p))
}

fn hash_file(path: &Path) -> PResult<String> {
    let mut f = File::open(path).map_err(|e| ctx(&format!("open {}", path.display()), e))?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes)
        .map_err(|e| ctx(&format!("read {}", path.display()), e))?;
    Ok(blake3_hex(&bytes))
}

pub fn move_with_journal(
    journal_path: &Path,
    root: &Path,
    src_rel: &str,
    dst_rel: &str,
    op_id: &str,
    point: Option<&str>,
) -> PResult<Value> {
    let src = safe_join(root, src_rel)?;
    let dst = safe_join(root, dst_rel)?;
    let hash = hash_file(&src)?;
    let item_id = "i-1".to_string();
    let mut journal = Journal::open(journal_path)?;
    journal.append(
        op_id,
        "intent",
        Some(item_id.clone()),
        json!({"op": "move", "src": src_rel, "dst": dst_rel, "hash": hash}),
    )?;
    failpoint(point, "after_intent_sync_before_mutation");
    let method = move_no_replace(&src, &dst)?;
    failpoint(point, "after_mutation_before_result");
    journal.append(
        op_id,
        "result",
        Some(item_id),
        json!({"status": "ok", "method": method}),
    )?;
    failpoint(point, "after_result");
    Ok(json!({"method": method}))
}

pub fn failpoint_journal(root: &Path, point: &str) -> PResult<()> {
    let journal_path = root.join("fixtures/journal/entries.jsonl");
    let src_rel = "fixtures/media/src.jpg";
    let dst_rel = "fixtures/media/dst.jpg";
    let src = safe_join(root, src_rel)?;
    let dst = safe_join(root, dst_rel)?;
    if let Some(parent) = src.parent() {
        fs::create_dir_all(parent).map_err(|e| ctx("create fixture media dir", e))?;
    }
    if src.exists() {
        fs::remove_file(&src).map_err(|e| ctx("remove old fixture src", e))?;
    }
    if dst.exists() {
        fs::remove_file(&dst).map_err(|e| ctx("remove old fixture dst", e))?;
    }
    fs::write(&src, b"storage-proof-media").map_err(|e| ctx("write fixture media", e))?;
    let op_id = unique_id("op");
    match point {
        "mid_intent" => {
            if let Some(parent) = journal_path.parent() {
                fs::create_dir_all(parent).map_err(|e| ctx("create journal dir", e))?;
            }
            let partial = format!(
                "{{\"seq\":1,\"op_id\":\"{op_id}\",\"kind\":\"intent\",\"item_id\":\"i-1\",\"payload\":"
            );
            let mut f = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&journal_path)
                .map_err(|e| ctx("open journal for partial write", e))?;
            f.write_all(partial.as_bytes())
                .map_err(|e| ctx("write partial journal", e))?;
            exit_now(86);
        }
        "partial_destination" => {
            let hash = hash_file(&src)?;
            let mut journal = Journal::open(&journal_path)?;
            journal.append(
                &op_id,
                "intent",
                Some("i-1".into()),
                json!({"op": "move", "src": src_rel, "dst": dst_rel, "hash": hash}),
            )?;
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&dst)
                .map_err(|e| ctx("create partial destination", e))?;
            f.write_all(b"partial")
                .map_err(|e| ctx("write partial destination", e))?;
            exit_now(86);
        }
        "after_intent_sync_before_mutation"
        | "after_mutation_before_result"
        | "after_result" => {
            move_with_journal(
                &journal_path,
                root,
                src_rel,
                dst_rel,
                &op_id,
                Some(point),
            )?;
        }
        other => return Err(format!("unknown journal failpoint: {other}")),
    }
    Ok(())
}

pub fn reconcile_journal(journal_path: &Path, root: &Path) -> PResult<Value> {
    let initial = if journal_path.exists() {
        validate_journal(journal_path)?
    } else {
        JournalValidation {
            records: Vec::new(),
            last_seq: 0,
            valid_len: 0,
            torn_bytes: 0,
        }
    };
    let mut journal = Journal::open(journal_path)?;
    let completed: HashSet<(String, Option<String>)> = initial
        .records
        .iter()
        .filter(|r| r.kind == "result")
        .map(|r| (r.op_id.clone(), r.item_id.clone()))
        .collect();
    let mut reports = Vec::new();
    for rec in &initial.records {
        if rec.kind != "intent" || completed.contains(&(rec.op_id.clone(), rec.item_id.clone())) {
            continue;
        }
        let src_rel = rec.payload["src"].as_str().unwrap_or_default();
        let dst_rel = rec.payload["dst"].as_str().unwrap_or_default();
        let expected = rec.payload["hash"].as_str().unwrap_or_default();
        let src = safe_join(root, src_rel)?;
        let dst = safe_join(root, dst_rel)?;
        let src_hash = if src.is_file() { hash_file(&src).ok() } else { None };
        let dst_hash = if dst.is_file() { hash_file(&dst).ok() } else { None };
        let status = match (&src_hash, &dst_hash) {
            (None, Some(d)) if d == expected => "ok_recovered",
            (Some(s), None) if s == expected => "failed_source_kept",
            (Some(s), Some(d)) if s == expected && d == expected => "conflict_both_exist",
            (Some(s), Some(d)) if s != expected || d != expected => "conflict_content_changed",
            (None, None) => "missing_both",
            _ => "conflict_unknown",
        };
        if status != "ok_recovered" && status != "failed_source_kept" && status != "conflict_both_exist" && status != "conflict_content_changed" && status != "missing_both" && status != "conflict_unknown" {
            return Err(format!("unexpected reconcile status {status}"));
        }
        journal.append(
            &rec.op_id,
            "result",
            rec.item_id.clone(),
            json!({"status": status, "recovered": true}),
        )?;
        reports.push(json!({
            "op_id": rec.op_id,
            "item_id": rec.item_id,
            "status": status,
        }));
    }
    Ok(json!({
        "records_before": initial.records.len(),
        "last_seq_before": initial.last_seq,
        "torn_bytes_repaired": initial.torn_bytes,
        "settled": reports,
    }))
}

pub fn append_synthetic(lock_path: &Path, journal_path: &Path, count: usize, prefix: &str) -> PResult<Value> {
    let _lock = FileLock::acquire(lock_path)?;
    let mut journal = Journal::open(journal_path)?;
    let first = journal.last_seq() + 1;
    for i in 0..count {
        let op_id = format!("{prefix}-{i}-{}", unix_ms());
        journal.append(
            &op_id,
            "intent",
            Some(format!("item-{i}")),
            json!({"op": "synthetic", "prefix": prefix, "i": i}),
        )?;
        journal.append(
            &op_id,
            "result",
            Some(format!("item-{i}")),
            json!({"status": "ok"}),
        )?;
    }
    Ok(json!({"first_seq": first, "last_seq": journal.last_seq(), "records_added": count * 2}))
}

pub fn sleep_ms(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

pub fn wait_for_file(path: &Path, timeout: Duration) -> bool {
    let start = std::time::Instant::now();
    while start.elapsed() < timeout {
        if path.exists() {
            return true;
        }
        sleep_ms(20);
    }
    false
}

pub fn list_temps(dir: &Path) -> PResult<Vec<String>> {
    let mut out = Vec::new();
    if !dir.exists() {
        return Ok(out);
    }
    for entry in fs::read_dir(dir).map_err(|e| ctx(&format!("read dir {}", dir.display()), e))? {
        let entry = entry.map_err(|e| ctx("read dir entry", e))?;
        let name = entry.file_name().to_string_lossy().to_string();
        if is_tmp_name(&name) {
            out.push(name);
        }
    }
    out.sort();
    Ok(out)
}

pub fn hash_map_for_keys(records: &[JournalRecord]) -> HashMap<String, u64> {
    let mut out = HashMap::new();
    for r in records {
        *out.entry(r.op_id.clone()).or_insert(0) += 1;
    }
    out
}
