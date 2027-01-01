//! Portable library trash. Sidecars under `.sift/trash/` are authoritative.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{ErrorCode, coded};
use crate::fsutil;
use crate::library::{Library, now_rfc3339};
use crate::paths::{RelPath, ensure_no_symlink, is_protected};
use crate::plan::{CleanItem, PlanFile};

pub const TRASH_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrashState {
    Prepared,
    Trashed,
    Restoring,
    Restored,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrashSidecar {
    pub schema_version: u32,
    pub trash_id: String,
    pub state: TrashState,
    pub source: RelPath,
    pub trash_path: RelPath,
    pub content_hash: String,
    pub size: u64,
    pub mtime_ns: i64,
    pub original_name: String,
    pub cleaned_at: String,
    pub group_id: String,
    pub group_kind: String,
    pub keeper: RelPath,
    pub keeper_hash: String,
    pub dedup_plan_id: String,
    pub dedup_plan_digest: String,
    pub review_digest: String,
    pub clean_plan_id: String,
    pub clean_plan_digest: String,
    pub operation_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashCounts {
    pub items: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashIndex {
    pub schema_version: u32,
    pub items: Vec<TrashSidecar>,
    pub count: usize,
    pub bytes: u64,
}

pub fn validate_trash_id(id: &str) -> Result<()> {
    if !id.starts_with("tr-")
        || id.len() < 4
        || id.len() > 80
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        bail!(coded(
            ErrorCode::InvalidInput,
            format!("invalid trash id: {id}")
        ));
    }
    Ok(())
}

pub fn sidecar_path(library: &Library, trash_id: &str) -> Result<PathBuf> {
    validate_trash_id(trash_id)?;
    Ok(library.trash_sidecar_dir().join(format!("{trash_id}.json")))
}

pub fn trash_rel_path(trash_id: &str, original_name: &str) -> Result<RelPath> {
    validate_trash_id(trash_id)?;
    if original_name.is_empty()
        || original_name == "."
        || original_name == ".."
        || original_name.contains('/')
        || original_name.contains('\\')
        || original_name.contains('\0')
        || original_name.chars().any(char::is_control)
    {
        bail!(coded(
            ErrorCode::InvalidInput,
            format!("invalid original file name: {original_name:?}")
        ));
    }
    RelPath::parse(&format!(".sift/Trash/{trash_id}/{original_name}"))
}

pub fn write_sidecar_new(library: &Library, sidecar: &TrashSidecar) -> Result<()> {
    validate_sidecar(library, sidecar)?;
    fsutil::create_dir_synced(&library.trash_sidecar_dir())?;
    let path = sidecar_path(library, &sidecar.trash_id)?;
    let bytes = format!("{}\n", serde_json::to_string_pretty(sidecar)?);
    fsutil::atomic_create_new(&path, bytes.as_bytes())
}

pub fn replace_sidecar(library: &Library, sidecar: &TrashSidecar) -> Result<()> {
    validate_sidecar(library, sidecar)?;
    fsutil::create_dir_synced(&library.trash_sidecar_dir())?;
    let path = sidecar_path(library, &sidecar.trash_id)?;
    let bytes = format!("{}\n", serde_json::to_string_pretty(sidecar)?);
    fsutil::atomic_write(&path, bytes.as_bytes())
}

pub fn read_sidecar(library: &Library, trash_id: &str) -> Result<Option<TrashSidecar>> {
    let path = sidecar_path(library, trash_id)?;
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err.into()),
    };
    let sidecar: TrashSidecar = serde_json::from_str(&text)
        .with_context(|| format!("parse trash sidecar {}", path.display()))?;
    if sidecar.trash_id != trash_id {
        bail!(coded(
            ErrorCode::SourceChanged,
            format!("trash sidecar id mismatch in {}", path.display())
        ));
    }
    validate_sidecar(library, &sidecar)?;
    Ok(Some(sidecar))
}

pub fn validate_sidecar(library: &Library, sidecar: &TrashSidecar) -> Result<()> {
    if sidecar.schema_version != TRASH_SCHEMA_VERSION {
        bail!(coded(
            ErrorCode::InvalidInput,
            format!(
                "unsupported trash sidecar schema {}",
                sidecar.schema_version
            )
        ));
    }
    validate_trash_id(&sidecar.trash_id)?;
    if is_protected(&sidecar.source) {
        bail!(coded(
            ErrorCode::InvalidInput,
            "trash sidecar source is a protected path"
        ));
    }
    let prefix = format!(".sift/Trash/{}/", sidecar.trash_id);
    if !sidecar.trash_path.as_str().starts_with(&prefix)
        || sidecar.trash_path.as_str().split('/').count() != 4
    {
        bail!(coded(
            ErrorCode::SourceChanged,
            "trash sidecar path does not match its id"
        ));
    }
    if sidecar.trash_path.file_name() != sidecar.original_name
        || sidecar.original_name.contains('/')
        || sidecar.original_name.contains('\\')
    {
        bail!(coded(
            ErrorCode::SourceChanged,
            "trash sidecar original name does not match path"
        ));
    }
    if sidecar.content_hash.is_empty() || !sidecar.content_hash.starts_with("blake3:") {
        bail!(coded(
            ErrorCode::InvalidInput,
            "trash sidecar is missing a content hash"
        ));
    }
    ensure_no_symlink(library.root(), &sidecar.source)?;
    ensure_no_symlink(library.root(), &sidecar.trash_path)?;
    Ok(())
}

pub fn list_sidecars(library: &Library) -> Result<Vec<TrashSidecar>> {
    let dir = library.trash_sidecar_dir();
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut entries: Vec<_> = fs::read_dir(&dir)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    let mut out = Vec::new();
    for entry in entries {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some(id) = name.strip_suffix(".json") else {
            continue;
        };
        if let Some(sidecar) = read_sidecar(library, id)? {
            out.push(sidecar);
        }
    }
    Ok(out)
}

pub fn active_sidecars(library: &Library) -> Result<Vec<TrashSidecar>> {
    Ok(list_sidecars(library)?
        .into_iter()
        .filter(|s| {
            matches!(
                s.state,
                TrashState::Prepared | TrashState::Trashed | TrashState::Restoring
            )
        })
        .collect())
}

pub fn rebuild_index(library: &Library) -> Result<TrashIndex> {
    let mut items: Vec<_> = list_sidecars(library)?
        .into_iter()
        .filter(|s| s.state == TrashState::Trashed)
        .filter(|s| {
            let path = library.to_absolute(&s.trash_path);
            fs::symlink_metadata(&path)
                .map(|m| m.file_type().is_file() && !m.file_type().is_symlink())
                .unwrap_or(false)
        })
        .collect();
    items.sort_by(|a, b| {
        a.cleaned_at
            .cmp(&b.cleaned_at)
            .then(a.trash_id.cmp(&b.trash_id))
    });
    let bytes = items.iter().map(|s| s.size).sum();
    let index = TrashIndex {
        schema_version: TRASH_SCHEMA_VERSION,
        count: items.len(),
        bytes,
        items,
    };
    let path = library.state_dir().join("trash-index.json");
    fsutil::atomic_write(
        &path,
        format!("{}\n", serde_json::to_string_pretty(&index)?).as_bytes(),
    )?;
    Ok(index)
}

pub fn sidecar_counts(library: &Library) -> Result<TrashCounts> {
    let items: Vec<_> = list_sidecars(library)?
        .into_iter()
        .filter(|s| s.state == TrashState::Trashed)
        .filter(|s| {
            let path = library.to_absolute(&s.trash_path);
            fs::symlink_metadata(&path)
                .map(|m| m.file_type().is_file() && !m.file_type().is_symlink())
                .unwrap_or(false)
        })
        .collect();
    Ok(TrashCounts {
        items: items.len(),
        bytes: items.iter().map(|s| s.size).sum(),
    })
}

pub fn remove_sidecar(library: &Library, trash_id: &str) -> Result<()> {
    let path = sidecar_path(library, trash_id)?;
    match fs::remove_file(&path) {
        Ok(()) => {
            if let Some(parent) = path.parent() {
                fsutil::sync_dir(parent)?;
            }
            Ok(())
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.into()),
    }
}

pub fn remove_empty_trash_dir(library: &Library, trash_id: &str) -> Result<()> {
    validate_trash_id(trash_id)?;
    let path = library.root().join(".sift").join("Trash").join(trash_id);
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err.into()),
    };
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Ok(());
    }
    if fs::read_dir(&path)?.next().is_none() {
        fs::remove_dir(&path)?;
        if let Some(parent) = path.parent() {
            fsutil::sync_dir(parent)?;
        }
    }
    Ok(())
}

pub fn ensure_trash_dir(library: &Library, trash_id: &str) -> Result<PathBuf> {
    validate_trash_id(trash_id)?;
    let root = library.root().join(".sift").join("Trash");
    fsutil::create_dir_synced(&root)?;
    let dir = root.join(trash_id);
    fsutil::create_dir_synced(&dir)?;
    Ok(dir)
}

/// Verify that `rel` does not exist and has no case-folded collision.
pub fn ensure_absent_casefold(library: &Library, rel: &RelPath) -> Result<()> {
    ensure_no_symlink(library.root(), rel)?;
    let parts: Vec<&str> = rel.as_str().split('/').collect();
    let mut current = library.root().to_path_buf();
    for (index, part) in parts.iter().enumerate() {
        if !current.is_dir() {
            return Ok(());
        }
        let folded = part.to_lowercase();
        let mut exact = false;
        let mut folded_other = None;
        for entry in fs::read_dir(&current)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if name == *part {
                exact = true;
            } else if name.to_lowercase() == folded {
                folded_other = Some(name.to_string());
            }
        }
        if let Some(other) = folded_other {
            bail!(coded(
                ErrorCode::Conflict,
                format!("case-folded path collision: {rel} conflicts with {other}")
            ));
        }
        if !exact {
            return Ok(());
        }
        current.push(part);
        let meta = fs::symlink_metadata(&current)?;
        if index + 1 == parts.len() {
            bail!(coded(
                ErrorCode::Conflict,
                format!("destination already exists: {rel}")
            ));
        }
        if !meta.is_dir() {
            bail!(coded(
                ErrorCode::Conflict,
                format!("destination path component is not a directory: {rel}")
            ));
        }
    }
    Ok(())
}

pub fn check_regular_hash(path: &Path, expected_hash: &str, stage: &str) -> Result<()> {
    let meta = fs::symlink_metadata(path).map_err(|_| {
        coded(
            ErrorCode::SourceMissing,
            format!("{stage} file is missing: {}", path.display()),
        )
    })?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        bail!(coded(
            ErrorCode::SourceChanged,
            format!("{stage} file is not regular: {}", path.display())
        ));
    }
    let actual = format!("blake3:{}", crate::scan::hash_file(path)?);
    if actual != expected_hash {
        bail!(coded(
            ErrorCode::SourceChanged,
            format!("{stage} content changed: {}", path.display())
        ));
    }
    Ok(())
}

pub fn new_sidecar(item: &CleanItem, plan: &PlanFile, operation_id: &str) -> Result<TrashSidecar> {
    let clean = plan
        .clean
        .as_ref()
        .ok_or_else(|| coded(ErrorCode::InvalidInput, "clean plan is missing body"))?;
    Ok(TrashSidecar {
        schema_version: TRASH_SCHEMA_VERSION,
        trash_id: item.trash_id.clone(),
        state: TrashState::Prepared,
        source: item.source.clone(),
        trash_path: item.trash_path.clone(),
        content_hash: item.content_hash.clone(),
        size: item.size,
        mtime_ns: item.mtime_ns,
        original_name: item.source.file_name().to_string(),
        cleaned_at: now_rfc3339()?,
        group_id: item.group_id.clone(),
        group_kind: item.group_kind.clone(),
        keeper: item.keeper.clone(),
        keeper_hash: item.keeper_hash.clone(),
        dedup_plan_id: clean.dedup_plan_id.clone(),
        dedup_plan_digest: clean.dedup_plan_digest.clone(),
        review_digest: clean.review_digest.clone(),
        clean_plan_id: plan.plan_id.clone(),
        clean_plan_digest: plan.digest.clone(),
        operation_id: operation_id.to_string(),
    })
}

pub fn parse_trash_id_from_path(rel: &RelPath) -> Option<&str> {
    let mut parts = rel.as_str().split('/');
    if parts.next()? != ".sift" || parts.next()? != "Trash" {
        return None;
    }
    let id = parts.next()?;
    parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    Some(id)
}
