use anyhow::{Context, Result, bail};

use crate::error::{ErrorCode, coded};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Resolve a path that may not exist yet by canonicalizing its nearest existing ancestor.
pub fn resolve_existing(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|d| d.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    if let Ok(c) = abs.canonicalize() {
        return c;
    }
    let mut missing = Vec::new();
    let mut cur = abs.as_path();
    loop {
        if let Ok(c) = cur.canonicalize() {
            let mut out = c;
            for part in missing.iter().rev() {
                out.push(part);
            }
            return out;
        }
        match (cur.parent(), cur.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name.to_os_string());
                cur = parent;
            }
            _ => return abs,
        }
    }
}

/// True when a filesystem operation failed because the destination exists.
pub(crate) fn is_exists_error(e: &io::Error) -> bool {
    #[cfg(target_os = "windows")]
    {
        e.kind() == io::ErrorKind::AlreadyExists || matches!(e.raw_os_error(), Some(80 | 183))
    }
    #[cfg(not(target_os = "windows"))]
    {
        e.kind() == io::ErrorKind::AlreadyExists
    }
}

/// Atomic rename that fails with `AlreadyExists` instead of replacing `dst`.
pub fn rename_no_replace(src: &Path, dst: &Path) -> io::Result<()> {
    rename_no_replace_impl(src, dst)
}

#[cfg(any(
    target_os = "android",
    all(target_os = "linux", any(target_env = "gnu", target_env = "musl"))
))]
fn rename_no_replace_impl(src: &Path, dst: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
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

#[cfg(target_os = "macos")]
fn rename_no_replace_impl(src: &Path, dst: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let csrc = CString::new(src.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))?;
    let cdst = CString::new(dst.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))?;
    let rc = unsafe { libc::renamex_np(csrc.as_ptr(), cdst.as_ptr(), libc::RENAME_EXCL) };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(target_os = "windows")]
fn rename_no_replace_impl(src: &Path, dst: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
    let wide = |p: &Path| -> Vec<u16> {
        p.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    };
    let wsrc = wide(src);
    let wdst = wide(dst);
    let ok = unsafe { MoveFileExW(wsrc.as_ptr(), wdst.as_ptr(), MOVEFILE_WRITE_THROUGH) };
    if ok != 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(any(
    target_os = "windows",
    target_os = "macos",
    target_os = "android",
    all(target_os = "linux", any(target_env = "gnu", target_env = "musl"))
)))]
fn rename_no_replace_impl(_src: &Path, _dst: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "atomic no-replace rename not supported on this target",
    ))
}

pub fn sync_file(path: &Path) -> Result<()> {
    // windows FlushFileBuffers needs a write handle; open read-write
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .with_context(|| format!("open {} for sync", path.display()))?
        .sync_all()
        .with_context(|| format!("sync {}", path.display()))
}

#[cfg(unix)]
pub fn sync_dir(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty() || !path.is_dir() {
        return Ok(());
    }
    File::open(path)
        .with_context(|| format!("open dir {}", path.display()))?
        .sync_all()
        .with_context(|| format!("sync dir {}", path.display()))
}

#[cfg(not(unix))]
pub fn sync_dir(_path: &Path) -> Result<()> {
    Ok(())
}

/// Unique temp path in the destination directory, using sift's recognizable prefix.
pub fn tmp_path(dst: &Path) -> PathBuf {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let name = format!(".sift-tmp-{}-{}", std::process::id(), seq);
    match dst.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(name),
        _ => PathBuf::from(name),
    }
}

/// True for temp files created by sift's copy/atomic-write paths.
pub fn is_tmp_name(name: &str) -> bool {
    name.starts_with('.') && name.contains(".sift-tmp-")
}

pub fn ensure_out_not_covering_roots(out: &Path, roots: &[PathBuf]) -> Result<()> {
    let out_abs = resolve_existing(out);
    for root in roots {
        let root_abs = resolve_existing(root);
        if root_abs.starts_with(&out_abs) {
            return Err(coded(
                ErrorCode::InvalidInput,
                format!(
                    "scan root {} is inside output root {}; choose a different --out",
                    root_abs.display(),
                    out_abs.display()
                ),
            ));
        }
    }
    Ok(())
}

pub fn create_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    Ok(())
}

/// Free and total bytes on the filesystem containing `path` (or nearest existing ancestor).
pub fn disk_space(path: &Path) -> Option<(u64, u64)> {
    let resolved = resolve_existing(path);
    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let c = CString::new(resolved.as_os_str().as_bytes()).ok()?;
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
            return None;
        }
        let fr = st.f_frsize as u64;
        Some((st.f_bavail as u64 * fr, st.f_blocks as u64 * fr))
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let wide: Vec<u16> = resolved
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let (mut free, mut total, mut total_free) = (0u64, 0u64, 0u64);
        let ok =
            unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, &mut total_free) };
        if ok == 0 { None } else { Some((free, total)) }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = resolved;
        None
    }
}

/// Write bytes to a temp file, fsync, rename over `path`, fsync the parent dir.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    create_parent(path)?;
    let tmp = tmp_path(path);
    let res = (|| -> Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .with_context(|| format!("create {}", tmp.display()))?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
            .with_context(|| format!("rename {} -> {}", tmp.display(), path.display()))?;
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

/// Atomically create a new file without replacing an existing one.
pub fn atomic_create_new(path: &Path, bytes: &[u8]) -> Result<()> {
    create_parent(path)?;
    let tmp = tmp_path(path);
    let res = (|| -> Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .with_context(|| format!("create {}", tmp.display()))?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        match rename_no_replace(&tmp, path) {
            Ok(()) => {}
            Err(e) if is_exists_error(&e) => {
                return Err(coded(
                    ErrorCode::Conflict,
                    format!("file already exists: {}", path.display()),
                ));
            }
            Err(_) => {
                // Filesystems without no-replace rename use exclusive placement.
                copy_create_new(&tmp, path)?;
                let _ = fs::remove_file(&tmp);
            }
        }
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

/// Create a directory and its parents, then sync the nearest existing parent.
pub fn create_dir_synced(path: &Path) -> Result<()> {
    let existed = path.is_dir();
    fs::create_dir_all(path).with_context(|| format!("create {}", path.display()))?;
    if !existed && let Some(parent) = path.parent() {
        sync_dir(parent)?;
    }
    Ok(())
}

/// Create a hard link without replacing an existing destination.
pub fn hard_link_no_replace(src: &Path, dst: &Path) -> Result<()> {
    create_parent(dst)?;
    let linked = match fs::hard_link(src, dst) {
        Ok(()) => Ok(()),
        #[cfg(target_os = "android")]
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            // Android SELinux denies hard links in app storage. A symlink keeps
            // the Link action usable without changing the source file.
            std::os::unix::fs::symlink(src, dst)
        }
        Err(e) if is_exists_error(&e) || e.kind() == io::ErrorKind::AlreadyExists => {
            return Err(coded(
                ErrorCode::Conflict,
                format!("destination exists: {}", dst.display()),
            ));
        }
        Err(e) => Err(e),
    };
    match linked {
        Ok(()) => {
            if let Some(parent) = dst.parent() {
                sync_dir(parent)?;
            }
            Ok(())
        }
        Err(e) => Err(e).with_context(|| format!("link {} -> {}", src.display(), dst.display())),
    }
}

/// Copy `src` into a new temp file at `tmp` (must not exist) and fsync it.
pub fn copy_to_new_tmp(src: &Path, tmp: &Path) -> Result<()> {
    let mut input = File::open(src).with_context(|| format!("open {}", src.display()))?;
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(tmp)
        .with_context(|| format!("create {}", tmp.display()))?;
    let res = (|| -> Result<()> {
        io::copy(&mut input, &mut out)?;
        out.sync_all()?;
        Ok(())
    })();
    if res.is_err() {
        drop(out);
        let _ = fs::remove_file(tmp);
    }
    res
}

/// Create `dst` exclusively and copy `src` into it, fsync. Never overwrites;
/// removes the partial destination on failure.
pub fn copy_create_new(src: &Path, dst: &Path) -> Result<()> {
    let mut input = File::open(src).with_context(|| format!("open {}", src.display()))?;
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dst)
        .with_context(|| format!("create {}", dst.display()))?;
    let res = (|| -> Result<()> {
        io::copy(&mut input, &mut out)?;
        out.sync_all()?;
        Ok(())
    })();
    if res.is_err() {
        drop(out);
        let _ = fs::remove_file(dst);
    }
    res
}

fn place_tmp_no_replace(tmp: &Path, dst: &Path) -> Result<()> {
    match rename_no_replace(tmp, dst) {
        Ok(()) => return Ok(()),
        Err(e) if is_exists_error(&e) => {
            return Err(coded(
                ErrorCode::Conflict,
                format!("destination exists: {}", dst.display()),
            ));
        }
        Err(_) => {}
    }
    match fs::hard_link(tmp, dst) {
        Ok(()) => {
            let _ = fs::remove_file(tmp);
            return Ok(());
        }
        Err(e) if is_exists_error(&e) || e.kind() == io::ErrorKind::AlreadyExists => {
            return Err(coded(
                ErrorCode::Conflict,
                format!("destination exists: {}", dst.display()),
            ));
        }
        Err(_) => {}
    }
    copy_create_new(tmp, dst)?;
    let _ = fs::remove_file(tmp);
    Ok(())
}

fn remove_own_destination(dst: &Path) {
    let _ = fs::remove_file(dst);
    if let Some(parent) = dst.parent() {
        let _ = sync_dir(parent);
    }
}

/// Move a regular file to a new path without replacing an existing destination.
/// Uses atomic no-replace rename first, then a synced temporary copy that is
/// verified before placement and before the source is removed.
#[cfg(unix)]
pub fn move_no_replace(src: &Path, dst: &Path) -> Result<()> {
    move_no_replace_impl(src, dst, true)
}

/// Rename without per-move directory fsync. Caller syncs touched directories
/// before committing the operation or on recovery.
#[cfg(unix)]
pub fn move_no_replace_deferred(src: &Path, dst: &Path) -> Result<()> {
    move_no_replace_impl(src, dst, false)
}

#[cfg(unix)]
fn move_no_replace_impl(src: &Path, dst: &Path, sync: bool) -> Result<()> {
    create_parent(dst)?;
    let src_parent = src.parent().map(|p| p.to_path_buf());
    match rename_no_replace(src, dst) {
        Ok(()) => {
            if sync {
                if let Some(p) = dst.parent() {
                    sync_dir(p)?;
                }
                if let Some(p) = &src_parent {
                    sync_dir(p)?;
                }
            }
            return Ok(());
        }
        Err(e) if is_exists_error(&e) => {
            return Err(coded(
                ErrorCode::Conflict,
                format!("destination exists: {}", dst.display()),
            ));
        }
        Err(_) => {}
    }
    let src_hash =
        crate::scan::hash_file(src).with_context(|| format!("hash source {}", src.display()))?;
    let tmp = tmp_path(dst);
    let res = (|| -> Result<()> {
        copy_to_new_tmp(src, &tmp)?;
        let tmp_hash = crate::scan::hash_file(&tmp)
            .with_context(|| format!("hash temporary copy {}", tmp.display()))?;
        if tmp_hash != src_hash {
            bail!("temporary copy verification failed for {}", dst.display());
        }
        place_tmp_no_replace(&tmp, dst)?;
        if let Some(parent) = dst.parent() {
            sync_dir(parent)?;
        }
        let dst_hash = crate::scan::hash_file(dst)
            .with_context(|| format!("hash destination {}", dst.display()))?;
        if dst_hash != src_hash {
            remove_own_destination(dst);
            bail!("destination verification failed for {}", dst.display());
        }
        if let Err(e) = fs::remove_file(src) {
            remove_own_destination(dst);
            return Err(e).with_context(|| format!("remove {}", src.display()));
        }
        if let Some(parent) = &src_parent {
            sync_dir(parent)?;
        }
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

/// No-replace placement: copy to a synced temp, then place into destination.
/// Never overwrites an existing destination.
pub fn place_no_replace(src: &Path, dst: &Path) -> Result<&'static str> {
    create_parent(dst)?;
    let tmp = tmp_path(dst);
    let res = (|| -> Result<()> {
        copy_to_new_tmp(src, &tmp)?;
        place_tmp_no_replace(&tmp, dst)?;
        if let Some(parent) = dst.parent() {
            sync_dir(parent)?;
        }
        Ok(())
    })();
    let _ = fs::remove_file(&tmp);
    res?;
    Ok("copied")
}

/// Fsync each unique directory once after a batch of placements.
pub fn sync_dirs(dirs: &std::collections::HashSet<PathBuf>) -> Result<()> {
    for dir in dirs {
        sync_dir(dir)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmpdir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sift-fsutil-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "windows",
        target_os = "android"
    ))]
    #[test]
    fn rename_no_replace_refuses_existing_and_moves_new() {
        let dir = tmpdir("rename");
        let src = dir.join("src.jpg");
        let dst = dir.join("dst.jpg");
        fs::write(&src, b"source").unwrap();
        fs::write(&dst, b"existing").unwrap();
        let err = rename_no_replace(&src, &dst).unwrap_err();
        assert!(is_exists_error(&err), "{err}");
        assert_eq!(fs::read(&src).unwrap(), b"source");
        assert_eq!(fs::read(&dst).unwrap(), b"existing");

        fs::remove_file(&dst).unwrap();
        rename_no_replace(&src, &dst).unwrap();
        assert!(!src.exists());
        assert_eq!(fs::read(&dst).unwrap(), b"source");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "windows",
        target_os = "android"
    ))]
    #[test]
    fn concurrent_rename_no_replace_has_single_winner() {
        let dir = tmpdir("renamerace");
        let src_a = dir.join("a.bin");
        let src_b = dir.join("b.bin");
        let dst = dir.join("dst.bin");
        fs::write(&src_a, b"AAAA").unwrap();
        fs::write(&src_b, b"BBBB").unwrap();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let b1 = barrier.clone();
        let b2 = barrier;
        let dst_a = dst.clone();
        let dst_b = dst.clone();
        let src_a_thread = src_a.clone();
        let src_b_thread = src_b.clone();
        let t1 = std::thread::spawn(move || {
            b1.wait();
            rename_no_replace(&src_a_thread, &dst_a).is_ok()
        });
        let t2 = std::thread::spawn(move || {
            b2.wait();
            rename_no_replace(&src_b_thread, &dst_b).is_ok()
        });
        let ok1 = t1.join().unwrap();
        let ok2 = t2.join().unwrap();
        assert_ne!(ok1, ok2, "exactly one rename must win");
        let data = fs::read(&dst).unwrap();
        assert!(data == b"AAAA" || data == b"BBBB");
        let remaining = [src_a.exists(), src_b.exists()]
            .into_iter()
            .filter(|e| *e)
            .count();
        assert_eq!(remaining, 1, "loser source must remain");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn atomic_write_replaces_and_leaves_no_tmp() {
        let dir = tmpdir("atomic");
        let p = dir.join("sub").join("x.json");
        atomic_write(&p, b"one").unwrap();
        atomic_write(&p, b"two").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"two");
        let leftovers: Vec<_> = fs::read_dir(p.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| is_tmp_name(n))
            .collect();
        assert!(leftovers.is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn out_inside_root_allowed_but_root_inside_out_rejected() {
        let dir = tmpdir("overlap");
        let root = dir.join("root");
        let out = root.join("out");
        fs::create_dir_all(&root).unwrap();
        assert!(ensure_out_not_covering_roots(&out, std::slice::from_ref(&root)).is_ok());
        assert!(ensure_out_not_covering_roots(&root, std::slice::from_ref(&out)).is_err());
        let other = dir.join("other");
        assert!(ensure_out_not_covering_roots(&other, std::slice::from_ref(&root)).is_ok());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn place_never_overwrites_existing_dst() {
        let dir = tmpdir("noreplace");
        let src = dir.join("src.jpg");
        let dst = dir.join("dst.jpg");
        fs::write(&src, b"new").unwrap();
        fs::write(&dst, b"user").unwrap();
        let err = place_no_replace(&src, &dst).unwrap_err();
        assert!(err.to_string().contains("destination exists"));
        assert_eq!(fs::read(&dst).unwrap(), b"user");
        assert!(
            !dir.read_dir()
                .unwrap()
                .any(|e| is_tmp_name(&e.unwrap().file_name().to_string_lossy()))
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn concurrent_place_has_single_winner() {
        let dir = tmpdir("race");
        let src_a = dir.join("a.bin");
        let src_b = dir.join("b.bin");
        let dst = dir.join("dst.bin");
        fs::write(&src_a, b"AAAA").unwrap();
        fs::write(&src_b, b"BBBB").unwrap();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let dst_a = dst.clone();
        let dst_b = dst.clone();
        let b1 = barrier.clone();
        let b2 = barrier;
        let t1 = std::thread::spawn(move || {
            b1.wait();
            place_no_replace(&src_a, &dst_a).is_ok()
        });
        let t2 = std::thread::spawn(move || {
            b2.wait();
            place_no_replace(&src_b, &dst_b).is_ok()
        });
        let ok1 = t1.join().unwrap();
        let ok2 = t2.join().unwrap();
        assert_ne!(ok1, ok2, "exactly one place must win");
        let data = fs::read(&dst).unwrap();
        assert!(data == b"AAAA" || data == b"BBBB");
        assert!(
            !dir.read_dir()
                .unwrap()
                .any(|e| is_tmp_name(&e.unwrap().file_name().to_string_lossy()))
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn place_never_creates_hardlinks() {
        use std::os::unix::fs::MetadataExt;
        let dir = tmpdir("place-copy");
        let src = dir.join("src.bin");
        let dst = dir.join("dst.bin");
        fs::write(&src, b"unique-bytes").unwrap();
        assert_eq!(place_no_replace(&src, &dst).unwrap(), "copied");
        let a = fs::metadata(&src).unwrap();
        let b = fs::metadata(&dst).unwrap();
        assert_ne!((a.dev(), a.ino()), (b.dev(), b.ino()));
        assert_eq!(b.nlink(), 1);
        assert_eq!(fs::read(&dst).unwrap(), b"unique-bytes");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_copy_removes_partial_tmp_and_dst() {
        let dir = tmpdir("copyfail");
        let src_dir = dir.join("srcdir");
        fs::create_dir_all(&src_dir).unwrap();
        let tmp = dir.join(".sift-tmp-1-0");
        assert!(copy_to_new_tmp(&src_dir, &tmp).is_err());
        assert!(!tmp.exists());
        let dst = dir.join("dst.bin");
        assert!(copy_create_new(&src_dir, &dst).is_err());
        assert!(!dst.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn read_only_destination_fails_cleanly() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tmpdir("readonly");
        let src = dir.join("src.jpg");
        let sub = dir.join("ro");
        fs::write(&src, b"data").unwrap();
        fs::create_dir_all(&sub).unwrap();
        fs::set_permissions(&sub, fs::Permissions::from_mode(0o555)).unwrap();
        let probe = sub.join("probe");
        if fs::write(&probe, b"x").is_ok() {
            // Running as root: permission failure cannot be simulated.
            let _ = fs::remove_file(&probe);
            let _ = fs::set_permissions(&sub, fs::Permissions::from_mode(0o755));
            fs::remove_dir_all(&dir).unwrap();
            return;
        }
        let dst = sub.join("dst.jpg");
        assert!(place_no_replace(&src, &dst).is_err());
        assert!(!dst.exists());
        fs::set_permissions(&sub, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!sub.read_dir().unwrap().any(|e| {
            let e = e.unwrap();
            is_tmp_name(&e.file_name().to_string_lossy())
        }));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn place_copies_when_hardlink_impossible_and_cleans_tmp() {
        let dir = tmpdir("copy");
        // A directory as source makes hardlink impossible, forcing copy error path.
        let src_dir = dir.join("dir");
        let dst = dir.join("dst");
        fs::create_dir_all(&src_dir).unwrap();
        assert!(place_no_replace(&src_dir, &dst).is_err());
        assert!(!dst.exists());
        assert!(
            !dir.read_dir()
                .unwrap()
                .any(|e| is_tmp_name(&e.unwrap().file_name().to_string_lossy()))
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn move_no_replace_moves_file_and_never_overwrites() {
        let dir = tmpdir("move");
        let src = dir.join("src.jpg");
        let dst = dir.join("dst.jpg");
        fs::write(&src, b"source").unwrap();
        fs::write(&dst, b"existing").unwrap();
        assert!(move_no_replace(&src, &dst).is_err());
        assert_eq!(fs::read(&src).unwrap(), b"source");
        assert_eq!(fs::read(&dst).unwrap(), b"existing");
        fs::remove_file(&dst).unwrap();
        move_no_replace(&src, &dst).unwrap();
        assert!(!src.exists());
        assert_eq!(fs::read(&dst).unwrap(), b"source");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn disk_space_reports_consistent_values() {
        let dir = tmpdir("diskspace");
        if let Some((free, total)) = disk_space(&dir) {
            assert!(total > 0);
            assert!(free <= total);
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
