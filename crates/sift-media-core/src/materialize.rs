use anyhow::{Result, bail};
use std::collections::HashSet;
use std::fs;
use std::time::UNIX_EPOCH;

use crate::error::{ErrorCode, coded};
use crate::library::Library;
use crate::paths::{RelPath, ensure_no_symlink, is_protected};
use crate::plan::{
    MaterializeMeta, PlanAction, PlanFile, PlanGroup, PlanItem, PlanMode, group_id, item_id,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewKind {
    Tags,
    Groups,
}

impl ViewKind {
    pub fn mode(self) -> PlanMode {
        match self {
            Self::Tags => PlanMode::MaterializeTags,
            Self::Groups => PlanMode::MaterializeGroups,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MaterializeRequest {
    pub kind: ViewKind,
    pub view_id: String,
    pub label: String,
    pub model_id: String,
    pub model_revision: String,
    pub recipe_id: String,
    pub taxonomy_hash: Option<String>,
    /// Library-relative source files selected from the virtual view.
    pub sources: Vec<RelPath>,
    /// False requests hard links. Unsupported links fail instead of copying.
    pub copy: bool,
}

fn mtime_ns(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

fn safe_component(value: &str, what: &str) -> Result<()> {
    if value.is_empty()
        || value == "."
        || value == ".."
        || value.starts_with('.')
        || value.contains('/')
        || value.contains('\\')
        || value.contains(':')
        || value.chars().any(char::is_control)
    {
        bail!(coded(
            ErrorCode::InvalidInput,
            format!("{what} is not a safe single path component: {value:?}")
        ));
    }
    Ok(())
}

/// Build a sealed plan that copies or links selected virtual-view members.
/// It reads sources but changes no media or cached semantic state.
pub fn create_materialization_plan(
    library: &Library,
    request: &MaterializeRequest,
) -> Result<PlanFile> {
    if request.model_id.is_empty()
        || request.model_revision.is_empty()
        || request.recipe_id.is_empty()
    {
        bail!(coded(
            ErrorCode::InvalidInput,
            "model id, revision, and recipe are required"
        ));
    }
    if request.view_id.is_empty() {
        bail!(coded(ErrorCode::InvalidInput, "view id is required"));
    }
    let mode = request.kind.mode();
    let component = match request.kind {
        ViewKind::Tags => {
            if request.taxonomy_hash.as_deref().unwrap_or("").is_empty() {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    "tag materialization needs a taxonomy hash"
                ));
            }
            safe_component(&request.label, "tag")?;
            request.label.clone()
        }
        ViewKind::Groups => {
            safe_component(&request.view_id, "group id")?;
            request.view_id.clone()
        }
    };
    let prefix_text = match request.kind {
        ViewKind::Tags => format!("Sift/Tags/{component}"),
        ViewKind::Groups => format!("Sift/Groups/{component}"),
    };
    let prefix = RelPath::parse(&prefix_text)?;
    let mut seen = HashSet::new();
    let mut items = Vec::with_capacity(request.sources.len());
    let mut warnings = Vec::new();
    let mut total_bytes = 0u64;

    for source in &request.sources {
        if !seen.insert(source.folded()) {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!("source appears more than once in view: {source}")
            ));
        }
        if is_protected(source) {
            bail!(coded(
                ErrorCode::Conflict,
                format!("view source is protected: {source}")
            ));
        }
        ensure_no_symlink(library.root(), source)?;
        let abs = library.to_absolute(source);
        let meta = fs::symlink_metadata(&abs).map_err(|_| {
            coded(
                ErrorCode::SourceMissing,
                format!("source is missing: {source}"),
            )
        })?;
        if !meta.file_type().is_file() || meta.file_type().is_symlink() {
            bail!(coded(
                ErrorCode::SourceChanged,
                format!("materialization source is not a regular file: {source}")
            ));
        }
        let hash = format!("blake3:{}", crate::scan::hash_file(&abs)?);
        let destination = RelPath::parse(&format!("{prefix_text}/{}", source.as_str()))?;
        let occupied = fs::symlink_metadata(library.to_absolute(&destination)).is_ok();
        let (action, reason) = if occupied {
            let msg = format!("destination already exists: {destination}");
            warnings.push(msg.clone());
            (PlanAction::Blocked, msg)
        } else if request.copy {
            total_bytes = total_bytes.saturating_add(meta.len());
            (PlanAction::Copy, "materialize.copy".to_string())
        } else {
            (PlanAction::Link, "materialize.link".to_string())
        };
        items.push(PlanItem {
            item_id: item_id(&library.meta().library_id, source, &hash),
            source: source.clone(),
            source_scope: crate::plan::PathScope::Library,
            kind: crate::media::classify_path(&abs)
                .map(|(_, k)| k.as_str().to_string())
                .unwrap_or_else(|| "file".to_string()),
            content_hash: hash,
            size: meta.len(),
            mtime_ns: mtime_ns(&meta),
            capture_date: None,
            capture_source: None,
            capture_datetime: None,
            group_id: None,
            destination,
            destination_scope: crate::plan::PathScope::Library,
            source_external: None,
            destination_external: None,
            action,
            reason,
            warnings: Vec::new(),
        });
    }
    if items.is_empty() {
        bail!(coded(ErrorCode::InvalidInput, "view has no selected files"));
    }

    let gid = group_id(&library.meta().library_id, mode, &prefix, &request.label);
    for item in &mut items {
        item.group_id = Some(gid.clone());
    }
    let group = PlanGroup {
        group_id: gid,
        label: request.label.clone(),
        destination: prefix,
        editable: false,
        mergeable: false,
        item_count: items.len(),
    };
    let meta = MaterializeMeta {
        model_id: request.model_id.clone(),
        model_revision: request.model_revision.clone(),
        recipe_id: request.recipe_id.clone(),
        taxonomy_hash: request.taxonomy_hash.clone(),
        view_id: request.view_id.clone(),
        total_bytes,
    };
    warnings.sort();
    warnings.dedup();
    PlanFile::new_materialize(
        &library.meta().library_id,
        library.read_revision()?,
        mode,
        meta,
        vec![group],
        items,
        warnings,
    )
}
