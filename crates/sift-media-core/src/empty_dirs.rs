use anyhow::Result;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

const MANAGED_ROOTS: &[&str] = &["dates", "anyfiles", "trash"];

#[derive(Debug, Clone, Serialize)]
pub struct EmptyDirsReport {
    pub count: usize,
    pub dirs: Vec<String>,
}

fn parts(rel: &str) -> Vec<&str> {
    rel.split('/').filter(|p| !p.is_empty()).collect()
}

fn skip_subtree(rel: &str) -> bool {
    let parts = parts(rel);
    parts.iter().any(|p| p.starts_with('.'))
        || parts
            .first()
            .is_some_and(|p| p.eq_ignore_ascii_case("android"))
}

fn keep_dir(rel: &str) -> bool {
    let lower = rel.to_lowercase();
    let parts = parts(&lower);
    parts.len() == 1 && MANAGED_ROOTS.contains(&parts[0])
}

fn scan_removable(dir: &Path, rel: &str, out: &mut Vec<String>) -> Result<bool> {
    let mut removable = true;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let child_rel = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if skip_subtree(&child_rel) {
            removable = false;
            continue;
        }
        let file_type = entry.file_type()?;
        if file_type.is_dir() && !file_type.is_symlink() {
            let child_removable = scan_removable(&entry.path(), &child_rel, out)?;
            if keep_dir(&child_rel) || !child_removable {
                removable = false;
            }
        } else {
            removable = false;
        }
    }
    let keep = keep_dir(rel);
    if removable && !rel.is_empty() && !keep {
        out.push(rel.to_string());
    }
    Ok(removable && !keep)
}

pub fn preview_empty_dirs(root: &Path) -> Result<EmptyDirsReport> {
    let mut dirs = Vec::new();
    if root.is_dir() {
        scan_removable(root, "", &mut dirs)?;
    }
    Ok(EmptyDirsReport {
        count: dirs.len(),
        dirs,
    })
}

pub fn clean_empty_dirs(root: &Path) -> Result<EmptyDirsReport> {
    let candidates = preview_empty_dirs(root)?;
    let mut removed = Vec::new();
    for rel in candidates.dirs {
        let mut path = root.to_path_buf();
        for part in parts(&rel) {
            path.push(part);
        }
        if fs::remove_dir(&path).is_ok() {
            removed.push(rel);
        }
    }
    Ok(EmptyDirsReport {
        count: removed.len(),
        dirs: removed,
    })
}

/// Remove empty ancestor directories above the given parent paths. Stops at the library root,
/// hidden/system paths, and managed tree roots.
pub fn prune_empty_dirs_from(root: &Path, starts: &[PathBuf]) -> u64 {
    let mut pruned = 0u64;
    for start in starts {
        let mut current = start.clone();
        loop {
            if current == root || !current.starts_with(root) {
                break;
            }
            let Ok(rel) = current.strip_prefix(root) else {
                break;
            };
            let rel = rel.to_string_lossy().replace('\\', "/");
            if skip_subtree(&rel) || keep_dir(&rel) {
                break;
            }
            let empty = match fs::read_dir(&current) {
                Ok(mut entries) => entries.next().is_none(),
                Err(_) => false,
            };
            if !empty || fs::remove_dir(&current).is_err() {
                break;
            }
            pruned += 1;
            let Some(parent) = current.parent() else {
                break;
            };
            current = parent.to_path_buf();
        }
    }
    pruned
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmpdir(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "sift-empty-dirs-{tag}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn preview_and_clean_remove_nested_empty_dirs_only() {
        let root = tmpdir("clean");
        fs::create_dir_all(root.join("2026/01-January/22-01-2026")).unwrap();
        fs::create_dir_all(root.join("keep")).unwrap();
        fs::write(root.join("keep/a.jpg"), b"x").unwrap();
        fs::create_dir_all(root.join(".hidden/empty")).unwrap();
        fs::create_dir_all(root.join("Android/data/empty")).unwrap();
        fs::create_dir_all(root.join(".sift/plans")).unwrap();
        fs::create_dir_all(root.join("Dates/Unsorted/2026/01-January")).unwrap();

        let preview = preview_empty_dirs(&root).unwrap();
        assert!(
            preview
                .dirs
                .iter()
                .any(|d| d == "2026/01-January/22-01-2026")
        );
        assert!(
            preview
                .dirs
                .iter()
                .any(|d| d == "Dates/Unsorted/2026/01-January")
        );
        assert!(!preview.dirs.iter().any(|d| d.starts_with(".hidden")));
        assert!(!preview.dirs.iter().any(|d| d.starts_with(".sift")));
        assert!(
            !preview
                .dirs
                .iter()
                .any(|d| d.eq_ignore_ascii_case("Android"))
        );
        assert!(!preview.dirs.iter().any(|d| d.eq_ignore_ascii_case("Dates")));

        let cleaned = clean_empty_dirs(&root).unwrap();
        assert!(cleaned.count > 0);
        assert!(!root.join("2026").exists());
        assert!(!root.join("Dates/Unsorted/2026/01-January").exists());
        assert!(root.join("Dates").is_dir());
        assert!(root.join("keep/a.jpg").is_file());
        assert!(root.join(".hidden/empty").is_dir());
        assert!(root.join("Android/data/empty").is_dir());
        assert!(root.join(".sift/plans").is_dir());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn prune_from_stops_at_managed_root() {
        let root = tmpdir("prune");
        fs::create_dir_all(root.join("Camera")).unwrap();
        fs::write(root.join("Camera/a.jpg"), b"x").unwrap();
        fs::create_dir_all(root.join("Dates/2026")).unwrap();
        fs::write(root.join("Dates/2026/a.jpg"), b"x").unwrap();
        fs::remove_file(root.join("Camera/a.jpg")).unwrap();
        fs::remove_file(root.join("Dates/2026/a.jpg")).unwrap();
        let removed = prune_empty_dirs_from(&root, &[root.join("Camera"), root.join("Dates/2026")]);
        assert_eq!(removed, 2);
        assert!(!root.join("Camera").exists());
        assert!(!root.join("Dates/2026").exists());
        assert!(root.join("Dates").is_dir());
        fs::remove_dir_all(&root).unwrap();
    }
}
