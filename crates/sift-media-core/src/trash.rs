use anyhow::Result;
#[cfg(not(target_os = "android"))]
use anyhow::bail;
use std::path::Path;

static TRASH_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    TRASH_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct TrashPlacement {
    /// Trash-side location: real trashed file path on Unix, or trash item id on Windows.
    pub location: String,
    /// Platform metadata needed to restore (trashinfo path on Linux, item JSON on Windows).
    pub meta: String,
}

#[allow(dead_code)]
pub enum TrashCheck {
    Missing,
    PresentNoHash,
    PresentHash(String),
}

/// Move a regular file to the OS trash/recycle bin.
pub fn move_to_trash(src: &Path) -> Result<TrashPlacement> {
    let _guard = lock();
    platform::move_to_trash(src)
}

/// Check whether the trashed item is still present; hash it when the platform exposes a path.
pub fn check_trashed(location: &str, meta: &str) -> Result<TrashCheck> {
    let _guard = lock();
    platform::check_trashed(location, meta)
}

/// Restore a trashed file to its original path. Refuses to overwrite.
pub fn restore_to(location: &str, meta: &str, original: &Path) -> Result<()> {
    let _guard = lock();
    platform::restore_to(location, meta, original)
}

/// Best-effort rollback for a crash between trash move and journal completion.
pub fn rollback_unfinished(src: &Path, hash: &str) -> Result<Option<()>> {
    let _guard = lock();
    platform::rollback_unfinished(src, hash)
}

#[cfg(all(unix, not(any(target_os = "macos", target_os = "android"))))]
mod platform {
    use super::*;
    use std::collections::HashSet;
    use std::fs;
    use std::path::{Path, PathBuf};

    use anyhow::Context;

    fn id_str(item: &trash::TrashItem) -> String {
        item.id.to_string_lossy().into_owned()
    }

    fn derive_paths(item: &trash::TrashItem) -> Option<(PathBuf, PathBuf)> {
        let info = PathBuf::from(&item.id);
        let stem = info.file_stem()?;
        let trash_root = info.parent()?.parent()?;
        let file = trash_root.join("files").join(stem);
        Some((info, file))
    }

    fn list_items() -> Result<Vec<trash::TrashItem>> {
        match trash::os_limited::list() {
            Ok(v) => Ok(v),
            Err(e) => {
                // An empty/missing trash folder can surface as an error on some setups.
                let msg = e.to_string();
                if msg.contains("No such file") || msg.contains("not found") {
                    Ok(Vec::new())
                } else {
                    Err(e).context("list trash")
                }
            }
        }
    }

    pub(super) fn move_to_trash(src: &Path) -> Result<TrashPlacement> {
        let before: HashSet<String> = list_items()?.iter().map(id_str).collect();
        trash::delete(src).with_context(|| format!("move {} to trash", src.display()))?;
        let src_abs = crate::fsutil::resolve_existing(src);
        let found = list_items()?
            .into_iter()
            .filter(|i| !before.contains(&id_str(i)) && i.original_path() == src_abs)
            .max_by_key(|i| i.time_deleted)
            .with_context(|| format!("find trashed item for {}", src.display()))?;
        let (info, file) = derive_paths(&found)
            .with_context(|| format!("derive trashed path from {}", found.id.to_string_lossy()))?;
        if !file.is_file() {
            bail!("trash file not found at {}", file.display());
        }
        Ok(TrashPlacement {
            location: file.to_string_lossy().into_owned(),
            meta: info.to_string_lossy().into_owned(),
        })
    }

    pub(super) fn check_trashed(location: &str, _meta: &str) -> Result<TrashCheck> {
        let file = Path::new(location);
        if !file.is_file() {
            return Ok(TrashCheck::Missing);
        }
        Ok(TrashCheck::PresentHash(crate::scan::hash_file(file)?))
    }

    pub(super) fn restore_to(location: &str, meta: &str, original: &Path) -> Result<()> {
        if original.exists() {
            bail!("destination exists: {}", original.display());
        }
        let file = Path::new(location);
        if !file.is_file() {
            bail!("trashed file missing: {}", location);
        }
        crate::fsutil::move_no_replace(file, original)?;
        let info = Path::new(meta);
        if info.is_file() {
            fs::remove_file(info).with_context(|| format!("remove {}", info.display()))?;
        }
        Ok(())
    }

    pub(super) fn rollback_unfinished(src: &Path, hash: &str) -> Result<Option<()>> {
        let src_abs = crate::fsutil::resolve_existing(src);
        let items: Vec<_> = list_items()?
            .into_iter()
            .filter(|i| i.original_path() == src_abs)
            .collect();
        for item in items {
            let Some((info, file)) = derive_paths(&item) else {
                continue;
            };
            if !file.is_file() {
                continue;
            }
            if crate::scan::hash_file(&file)? != hash {
                continue;
            }
            restore_to(&file.to_string_lossy(), &info.to_string_lossy(), src)?;
            if crate::scan::hash_file(src)? != hash {
                bail!("restored file hash mismatch for {}", src.display());
            }
            return Ok(Some(()));
        }
        Ok(None)
    }
}

#[cfg(target_os = "android")]
mod platform {
    use super::*;
    use crate::error::{ErrorCode, coded};

    fn unsupported() -> anyhow::Error {
        coded(
            ErrorCode::InvalidInput,
            "OS trash is not supported on Android; use portable trash plans",
        )
    }

    pub(super) fn move_to_trash(_src: &Path) -> Result<TrashPlacement> {
        Err(unsupported())
    }

    pub(super) fn check_trashed(_location: &str, _meta: &str) -> Result<TrashCheck> {
        Err(unsupported())
    }

    pub(super) fn restore_to(_location: &str, _meta: &str, _original: &Path) -> Result<()> {
        Err(unsupported())
    }

    pub(super) fn rollback_unfinished(_src: &Path, _hash: &str) -> Result<Option<()>> {
        Ok(None)
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use std::ffi::OsString;
    use std::fs;

    use anyhow::Context;

    fn trash_dir() -> Result<std::path::PathBuf> {
        let home = std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .context("HOME not set")?;
        Ok(home.join(".Trash"))
    }

    fn sidecar_for(location: &Path) -> std::path::PathBuf {
        let name = location
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        location.with_file_name(format!(".{name}.sift.json"))
    }

    fn unique_dst(dir: &Path, name: &OsString) -> std::path::PathBuf {
        let mut n = 1u32;
        loop {
            let candidate = if n == 1 {
                dir.join(name)
            } else {
                dir.join(format!("{} {n}", name.to_string_lossy()))
            };
            if !candidate.exists() && !sidecar_for(&candidate).exists() {
                return candidate;
            }
            n += 1;
        }
    }

    pub(super) fn move_to_trash(src: &Path) -> Result<TrashPlacement> {
        let dir = trash_dir()?;
        fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
        let name = src
            .file_name()
            .context("source has no file name")?
            .to_os_string();
        let dst = unique_dst(&dir, &name);
        let sidecar = sidecar_for(&dst);
        let original = crate::fsutil::resolve_existing(src);
        let meta_json = serde_json::json!({"original": original.to_string_lossy()}).to_string();
        crate::fsutil::move_no_replace(src, &dst)?;
        if let Err(e) = crate::fsutil::atomic_write(&sidecar, meta_json.as_bytes()) {
            let _ = crate::fsutil::move_no_replace(&dst, src);
            return Err(e).with_context(|| "write macOS trash sidecar");
        }
        Ok(TrashPlacement {
            location: dst.to_string_lossy().into_owned(),
            meta: sidecar.to_string_lossy().into_owned(),
        })
    }

    pub(super) fn check_trashed(location: &str, _meta: &str) -> Result<TrashCheck> {
        let file = Path::new(location);
        if !file.is_file() {
            return Ok(TrashCheck::Missing);
        }
        Ok(TrashCheck::PresentHash(crate::scan::hash_file(file)?))
    }

    pub(super) fn restore_to(location: &str, meta: &str, original: &Path) -> Result<()> {
        if original.exists() {
            bail!("destination exists: {}", original.display());
        }
        let file = Path::new(location);
        if !file.is_file() {
            bail!("trashed file missing: {}", location);
        }
        crate::fsutil::move_no_replace(file, original)?;
        if !meta.is_empty() {
            let sidecar = Path::new(meta);
            if sidecar.is_file() {
                let _ = fs::remove_file(sidecar);
            }
        }
        Ok(())
    }

    pub(super) fn rollback_unfinished(src: &Path, hash: &str) -> Result<Option<()>> {
        let dir = trash_dir()?;
        if !dir.is_dir() {
            return Ok(None);
        }
        let src_abs = crate::fsutil::resolve_existing(src)
            .to_string_lossy()
            .into_owned();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let sidecar = entry.path();
            let fname = sidecar
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            if !fname.starts_with('.') || !fname.ends_with(".sift.json") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&sidecar) else {
                continue;
            };
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
                continue;
            };
            if v.get("original").and_then(|x| x.as_str()) != Some(src_abs.as_str()) {
                continue;
            }
            let Some(trashed_name) = fname
                .strip_prefix('.')
                .and_then(|s| s.strip_suffix(".sift.json"))
            else {
                continue;
            };
            let location = dir.join(trashed_name);
            if !location.is_file() {
                continue;
            }
            if crate::scan::hash_file(&location)? != hash {
                continue;
            }
            restore_to(&location.to_string_lossy(), &sidecar.to_string_lossy(), src)?;
            return Ok(Some(()));
        }
        Ok(None)
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::ffi::OsString;
    use std::path::PathBuf;

    use anyhow::Context;
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize)]
    struct WinMeta {
        id: String,
        name: String,
        original_parent: String,
        time_deleted: i64,
    }

    fn list_items() -> Result<Vec<trash::TrashItem>> {
        trash::os_limited::list().context("list recycle bin")
    }

    fn norm_path(p: &Path) -> String {
        let resolved = crate::fsutil::resolve_existing(p);
        let s = resolved.to_string_lossy().into_owned();
        let s = if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{rest}")
        } else if let Some(rest) = s.strip_prefix(r"\\?\") {
            rest.to_string()
        } else {
            s
        };
        s.replace('/', "\\").to_lowercase()
    }

    fn same_path(a: &Path, b: &Path) -> bool {
        norm_path(a) == norm_path(b)
    }

    fn item_from_meta(meta: &str) -> Result<trash::TrashItem> {
        let m: WinMeta = serde_json::from_str(meta).context("parse trash metadata")?;
        Ok(trash::TrashItem {
            id: OsString::from(m.id),
            name: OsString::from(m.name),
            original_parent: PathBuf::from(m.original_parent),
            time_deleted: m.time_deleted,
        })
    }

    pub(super) fn move_to_trash(src: &Path) -> Result<TrashPlacement> {
        let before: std::collections::HashSet<String> = list_items()?
            .iter()
            .map(|i| i.id.to_string_lossy().into_owned())
            .collect();
        trash::delete(src).with_context(|| format!("move {} to recycle bin", src.display()))?;
        let src_abs = crate::fsutil::resolve_existing(src);
        let found = list_items()?
            .into_iter()
            .filter(|i| {
                !before.contains(&i.id.to_string_lossy().into_owned())
                    && same_path(&i.original_path(), &src_abs)
            })
            .max_by_key(|i| i.time_deleted)
            .with_context(|| format!("find recycle item for {}", src.display()))?;
        let meta = WinMeta {
            id: found.id.to_string_lossy().into_owned(),
            name: found.name.to_string_lossy().into_owned(),
            original_parent: found.original_parent.to_string_lossy().into_owned(),
            time_deleted: found.time_deleted,
        };
        Ok(TrashPlacement {
            location: meta.id.clone(),
            meta: serde_json::to_string(&meta)?,
        })
    }

    pub(super) fn check_trashed(location: &str, meta: &str) -> Result<TrashCheck> {
        let item = item_from_meta(meta)?;
        let id = item.id.to_string_lossy().into_owned();
        let present = list_items()?
            .iter()
            .any(|i| i.id.to_string_lossy() == id || i.id.to_string_lossy() == location);
        if present {
            Ok(TrashCheck::PresentNoHash)
        } else {
            Ok(TrashCheck::Missing)
        }
    }

    pub(super) fn restore_to(_location: &str, meta: &str, original: &Path) -> Result<()> {
        if original.exists() {
            bail!("destination exists: {}", original.display());
        }
        let item = item_from_meta(meta)?;
        trash::os_limited::restore_all([item]).map_err(|e| anyhow::anyhow!("restore: {e}"))?;
        Ok(())
    }

    pub(super) fn rollback_unfinished(src: &Path, hash: &str) -> Result<Option<()>> {
        let src_abs = crate::fsutil::resolve_existing(src);
        let items: Vec<trash::TrashItem> = list_items()?
            .into_iter()
            .filter(|i| same_path(&i.original_path(), &src_abs))
            .collect();
        let Some(item) = items.into_iter().max_by_key(|i| i.time_deleted) else {
            return Ok(None);
        };
        let meta = serde_json::to_string(&WinMeta {
            id: item.id.to_string_lossy().into_owned(),
            name: item.name.to_string_lossy().into_owned(),
            original_parent: item.original_parent.to_string_lossy().into_owned(),
            time_deleted: item.time_deleted,
        })?;
        restore_to(&item.id.to_string_lossy(), &meta, src)?;
        if crate::scan::hash_file(src)? == hash {
            Ok(Some(()))
        } else {
            let _ = trash::delete(src);
            anyhow::bail!(
                "rolled back recycle item hash mismatch for {}",
                src.display()
            );
        }
    }
}
