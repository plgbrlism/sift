use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};

use crate::date_policy::{Capture, DatePolicy};
use crate::library::Library;
use crate::media::{self, Kind};
use crate::paths::{self, RelPath};
use crate::plan::PlanIssue;
use crate::probe::{self, MediaFacts};

#[derive(Debug, Clone)]
pub struct SourceFile {
    pub rel: RelPath,
    pub kind: String,
    pub media_kind: Option<Kind>,
    pub hash: String,
    pub size: u64,
    pub mtime_ns: i64,
    pub date: Option<String>,
    pub date_source: Option<String>,
    pub datetime: Option<String>,
    pub facts: MediaFacts,
}

#[derive(Debug, Clone, Copy)]
pub struct ScanSpec {
    pub all_files: bool,
    pub facts: bool,
}

fn mtime_ns(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

fn hidden(name: &str) -> bool {
    name.starts_with('.')
}

fn partial_or_clutter(name: &str) -> bool {
    let folded = name.to_ascii_lowercase();
    if matches!(folded.as_str(), "desktop.ini" | "thumbs.db" | ".ds_store") {
        return true;
    }
    let dot = folded.rfind('.').unwrap_or(0);
    dot > 0
        && matches!(
            &folded[dot..],
            ".part" | ".crdownload" | ".download" | ".partial" | ".!qb"
        )
}

fn managed_tree(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "dates" | "events" | "locations" | "cameras" | "types" | "extensions" | "anyfiles"
    )
}

fn should_visit_dir(root: &Path, rel: Option<&RelPath>, name: &str) -> bool {
    if hidden(name) {
        return false;
    }
    if rel.is_none() {
        return true;
    }
    let rel = rel.unwrap();
    if paths::is_protected(rel) {
        return false;
    }
    let folded = rel.folded();
    if folded == "sift" {
        return true;
    }
    if let Some(rest) = folded.strip_prefix("sift/") {
        if rest.contains('/') {
            // Only the known managed tree roots and their descendants are sources.
            let known = rest.split('/').next().is_some_and(managed_tree);
            return known;
        }
        return managed_tree(rest);
    }
    if folded.contains('/') {
        // no special handling for ordinary folders
    }
    if let Some(first) = rel.as_str().split('/').next() {
        let top = first.to_ascii_lowercase();
        if top == "android" && root.join("Android").join("data").is_dir() {
            return false;
        }
    }
    true
}

fn scan_dir(
    root: &Path,
    dir: &Path,
    rel_dir: Option<&RelPath>,
    spec: ScanSpec,
    policy: &DatePolicy,
    out: &mut Vec<SourceFile>,
    issues: &mut Vec<PlanIssue>,
) -> Result<()> {
    let entries = match fs::read_dir(dir) {
        Ok(it) => it,
        Err(e) => {
            let path = rel_dir
                .map(|r| r.as_str().to_string())
                .unwrap_or_else(|| ".".into());
            issues.push(PlanIssue {
                code: "read_error".into(),
                path,
                message: format!("cannot read folder: {e}"),
            });
            return Ok(());
        }
    };
    let mut children: Vec<_> = entries.filter_map(|e| e.ok()).collect();
    children.sort_by_key(|e| e.file_name());
    for entry in children {
        let os_name = entry.file_name();
        let Some(name) = os_name.to_str() else {
            anyhow::bail!(crate::error::coded(
                crate::error::ErrorCode::InvalidInput,
                format!(
                    "file name is not valid UTF-8: {}",
                    os_name.to_string_lossy()
                )
            ));
        };
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            issues.push(PlanIssue {
                code: "read_error".into(),
                path: name.to_string(),
                message: "cannot read file metadata".into(),
            });
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let rel = match rel_dir {
            Some(parent) => parent.join(name)?,
            None => RelPath::parse(name)?,
        };
        if meta.file_type().is_dir() {
            if !should_visit_dir(root, Some(&rel), name) {
                continue;
            }
            scan_dir(root, &path, Some(&rel), spec, policy, out, issues)?;
            continue;
        }
        if !meta.file_type().is_file() {
            continue;
        }
        if hidden(name) {
            continue;
        }
        if spec.all_files && partial_or_clutter(name) {
            continue;
        }
        // Never touch legacy plan files during all-file modes.
        if spec.all_files
            && rel.parent().is_none()
            && matches!(name, "dates.plan.json" | "dedup.plan.json")
        {
            continue;
        }
        let media_hit = media::classify_path(&path);
        if !spec.all_files && media_hit.is_none() {
            continue;
        }
        let kind = media_hit
            .as_ref()
            .map(|(_, k)| k.as_str().to_string())
            .unwrap_or_else(|| "other".to_string());
        let media_kind = media_hit.map(|(_, k)| k);
        let hash = match crate::scan::hash_file(&path) {
            Ok(h) => format!("blake3:{h}"),
            Err(e) => {
                issues.push(PlanIssue {
                    code: "read_error".into(),
                    path: rel.as_str().to_string(),
                    message: format!("cannot hash file: {e}"),
                });
                continue;
            }
        };
        let capture = match media_kind {
            Some(k) => policy.resolve(&path, k),
            None => Capture {
                date: None,
                datetime: None,
                source: None,
            },
        };
        let facts = if spec.facts {
            match media_kind {
                Some(k) => probe::media_facts(&path, k),
                None => MediaFacts::default(),
            }
        } else {
            MediaFacts::default()
        };
        out.push(SourceFile {
            rel,
            kind,
            media_kind,
            hash,
            size: meta.len(),
            mtime_ns: mtime_ns(&meta),
            date: capture.date,
            date_source: capture.source,
            datetime: capture.datetime,
            facts,
        });
    }
    Ok(())
}

pub fn collect_sources(
    library: &Library,
    spec: ScanSpec,
) -> Result<(Vec<SourceFile>, Vec<PlanIssue>)> {
    let policy = DatePolicy::new(&library.meta().time_zone, None)?;
    let mut out = Vec::new();
    let mut issues = Vec::new();
    scan_dir(
        library.root(),
        library.root(),
        None,
        spec,
        &policy,
        &mut out,
        &mut issues,
    )
    .with_context(|| format!("walk {}", library.root().display()))?;
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    issues.sort_by(|a, b| a.path.cmp(&b.path).then_with(|| a.code.cmp(&b.code)));
    Ok((out, issues))
}

pub fn media_sources(library: &Library, facts: bool) -> Result<(Vec<SourceFile>, Vec<PlanIssue>)> {
    collect_sources(
        library,
        ScanSpec {
            all_files: false,
            facts,
        },
    )
}

pub fn all_sources(library: &Library, facts: bool) -> Result<(Vec<SourceFile>, Vec<PlanIssue>)> {
    collect_sources(
        library,
        ScanSpec {
            all_files: true,
            facts,
        },
    )
}

pub fn protected_or_unknown_sift(rel: &RelPath) -> bool {
    if paths::is_protected(rel) {
        return true;
    }
    rel.as_str().starts_with("Sift/") && !rel.as_str().starts_with("Sift/Dates/")
}

pub fn path_set(items: impl IntoIterator<Item = PathBuf>) -> BTreeSet<PathBuf> {
    items.into_iter().collect()
}
