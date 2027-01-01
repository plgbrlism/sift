use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::error::{ErrorCode, coded};

/// Shared-storage-safe lease lock. Android FUSE returns ENOSYS for POSIX flock,
/// so the claim is an exclusive directory with a heartbeat owner record.
pub const LOCK_LEASE_MS: u64 = 5000;
pub const LOCK_HEARTBEAT_MS: u64 = 1000;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn unique_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("lock-{}-{nanos}", std::process::id())
}

fn owner_json(token: &str, created_ms: u64, updated_ms: u64) -> String {
    #[cfg(unix)]
    let uid = unsafe { libc::getuid() };
    #[cfg(not(unix))]
    let uid = 0u32;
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

fn temp_path(path: &Path) -> PathBuf {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let name = format!(".sift-lock-tmp-{}-{seq}", std::process::id());
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(name),
        _ => PathBuf::from(name),
    }
}

fn write_owner(lock_dir: &Path, body: &str) -> Result<()> {
    let owner = lock_dir.join("owner.json");
    let tmp = temp_path(&owner);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .with_context(|| format!("create lock owner tmp {}", tmp.display()))?;
    let result = (|| -> Result<()> {
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, &owner)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn owner_token(lock_dir: &Path) -> Option<String> {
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
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn is_stale(lock_dir: &Path) -> bool {
    let Ok(meta) = fs::metadata(lock_dir) else {
        return true;
    };
    if !meta.is_dir() {
        return true;
    }
    unix_ms().saturating_sub(lock_updated_ms(lock_dir)) > LOCK_LEASE_MS
}

fn remove_path(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => {
            fs::remove_dir_all(path).with_context(|| format!("remove lock dir {}", path.display()))
        }
        Ok(_) => fs::remove_file(path).with_context(|| format!("remove lock {}", path.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).with_context(|| format!("stat lock {}", path.display())),
    }
}

#[derive(Debug)]
struct LeaseLock {
    path: PathBuf,
    token: String,
    stop: Arc<AtomicBool>,
    heartbeat: Option<JoinHandle<()>>,
}

impl LeaseLock {
    fn try_acquire(path: &Path) -> Result<Option<Self>> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("create lock dir {}", parent.display()))?;
        }
        for _ in 0..16 {
            match fs::create_dir(path) {
                Ok(()) => {
                    let token = unique_token();
                    let created = unix_ms();
                    let body = owner_json(&token, created, created);
                    if let Err(err) = write_owner(path, &body) {
                        let _ = remove_path(path);
                        return Err(err);
                    }
                    let stop = Arc::new(AtomicBool::new(false));
                    let stop_thread = Arc::clone(&stop);
                    let heartbeat_path = path.to_path_buf();
                    let heartbeat_token = token.clone();
                    let heartbeat = thread::spawn(move || {
                        while !stop_thread.load(Ordering::Relaxed) {
                            thread::sleep(Duration::from_millis(LOCK_HEARTBEAT_MS));
                            if stop_thread.load(Ordering::Relaxed) {
                                break;
                            }
                            let body = owner_json(&heartbeat_token, created, unix_ms());
                            if write_owner(&heartbeat_path, &body).is_err() {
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
                    if !is_stale(path) {
                        return Ok(None);
                    }
                    // Move stale claim aside first. Only one contender wins the
                    // rename; the exclusive mkdir picks one winner after it.
                    let stale = temp_path(path);
                    match fs::rename(path, &stale) {
                        Ok(()) => {
                            let _ = remove_path(&stale);
                        }
                        Err(_) => continue,
                    }
                }
                Err(e) => {
                    return Err(e).with_context(|| format!("create lock dir {}", path.display()));
                }
            }
        }
        Ok(None)
    }

    fn acquire(path: &Path) -> Result<Self> {
        Self::try_acquire(path)?.ok_or_else(|| {
            coded(
                ErrorCode::CatalogBusy,
                format!(
                    "catalog busy: another sift process holds {}",
                    path.display()
                ),
            )
        })
    }
}

impl Drop for LeaseLock {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.heartbeat.take() {
            let _ = handle.join();
        }
        if owner_token(&self.path).as_deref() == Some(self.token.as_str()) {
            let _ = remove_path(&self.path);
        }
    }
}

/// Exclusive lock on `<data-dir>/.sift.lock` for legacy internal modules.
#[derive(Debug)]
pub struct DataDirLock {
    _inner: LeaseLock,
}

impl DataDirLock {
    pub fn try_acquire(data_dir: &Path) -> Result<Option<Self>> {
        fs::create_dir_all(data_dir)
            .with_context(|| format!("create data dir {}", data_dir.display()))?;
        let path = data_dir.join(".sift.lock");
        Ok(LeaseLock::try_acquire(&path)?.map(|inner| Self { _inner: inner }))
    }

    pub fn acquire(data_dir: &Path) -> Result<Self> {
        match Self::try_acquire(data_dir)? {
            Some(lock) => Ok(lock),
            None => bail!(coded(
                ErrorCode::CatalogBusy,
                format!(
                    "catalog busy: another sift process holds {}",
                    data_dir.join(".sift.lock").display()
                ),
            )),
        }
    }
}

/// Exclusive lock on a library lock directory path such as `Sift/.sift/lock`.
#[derive(Debug)]
pub struct LibraryLock {
    _inner: LeaseLock,
}

impl LibraryLock {
    pub fn acquire(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("create lock dir {}", parent.display()))?;
        }
        Ok(Self {
            _inner: LeaseLock::acquire(path)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmpdir(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sift-lock-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn exclusive_lock_blocks_second_holder_until_release() {
        let dir = tmpdir("busy");
        let first = DataDirLock::acquire(&dir).unwrap();
        let err = DataDirLock::acquire(&dir).unwrap_err().to_string();
        assert!(err.contains("catalog busy"), "{err}");
        assert!(DataDirLock::try_acquire(&dir).unwrap().is_none());
        drop(first);
        let again = DataDirLock::acquire(&dir).unwrap();
        drop(again);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn stale_claim_recovers_after_lease() {
        let dir = tmpdir("stale");
        let lock = dir.join("lock");
        fs::create_dir(&lock).unwrap();
        let old = unix_ms().saturating_sub(LOCK_LEASE_MS + 1000);
        fs::write(lock.join("owner.json"), owner_json("dead", old, old)).unwrap();
        let recovered = LibraryLock::acquire(&lock).unwrap();
        drop(recovered);
        assert!(!lock.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
