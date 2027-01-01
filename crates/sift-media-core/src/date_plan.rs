use anyhow::{Context, Result};
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

use crate::dates;
use crate::error::{ErrorCode, coded};
use crate::fsutil;
use crate::library::Library;
use crate::media::{self, Kind};
use crate::paths::{RelPath, is_protected, relative_to};
use crate::plan::{
    Granularity, Layout, PlanAction, PlanFile, PlanGroup, PlanItem, PlanMode, PlanOptions,
    group_id, item_id, sorted_groups, sorted_items,
};
use crate::progress::Progress;

fn mtime_ns(meta: &fs::Metadata) -> i64 {
    match meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
    {
        Some(d) => d.as_nanos().min(i64::MAX as u128) as i64,
        None => 0,
    }
}

fn same_content(path: &Path, expected: &str) -> bool {
    path.is_file()
        && crate::scan::hash_file(path)
            .ok()
            .map(|h| format!("blake3:{h}"))
            .is_some_and(|h| h == expected)
}

fn short_tag(library_id: &str, rel: &RelPath) -> String {
    let mut h = blake3::Hasher::new();
    h.update(library_id.as_bytes());
    h.update(b"\0");
    h.update(rel.as_str().as_bytes());
    h.finalize().to_hex()[..8].to_string()
}

fn suffixed(rel: &RelPath, library_id: &str, source: &RelPath, attempt: usize) -> Result<RelPath> {
    let name = rel.file_name();
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, Some(e)),
        _ => (name, None),
    };
    let tag = short_tag(library_id, source);
    let file = if attempt <= 1 {
        match ext {
            Some(e) => format!("{stem}-{tag}.{e}"),
            None => format!("{stem}-{tag}"),
        }
    } else {
        match ext {
            Some(e) => format!("{stem}-{tag}-{attempt}.{e}"),
            None => format!("{stem}-{tag}-{attempt}"),
        }
    };
    let parent = rel.parent();
    match parent {
        Some(p) => p.join(&file),
        None => RelPath::parse(&file),
    }
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn date_label(date: Option<&str>, granularity: Granularity) -> Result<String> {
    let Some(date) = date else {
        return Ok("No Date".to_string());
    };
    let (y, m, _) = dates::parse_ymd(date).ok_or_else(|| {
        coded(
            ErrorCode::InvalidInput,
            format!("invalid capture date {date}"),
        )
    })?;
    let month = format!("{y:04}/{m:02}-{}", MONTHS[(m - 1) as usize]);
    match granularity {
        Granularity::Year => Ok(format!("{y:04}")),
        Granularity::Month => Ok(month),
        Granularity::Week => dates::week_of_month_parts(date)
            .map(|(_, _, week)| format!("{month}/week-{week}"))
            .ok_or_else(|| {
                coded(
                    ErrorCode::InvalidInput,
                    format!("invalid capture date {date}"),
                )
            }),
    }
}

fn strip_date_bucket(rel: &str) -> &str {
    let comps: Vec<&str> = rel.split('/').collect();
    let mut i = 0;
    if comps.first() == Some(&"Undated") {
        i = 1;
    } else if comps
        .first()
        .is_some_and(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()))
    {
        i = 1;
        if comps.get(i).is_some_and(|s| {
            s.len() == 7
                && s[..4].bytes().all(|b| b.is_ascii_digit())
                && s.as_bytes()[4] == b'-'
                && s[5..].bytes().all(|b| b.is_ascii_digit())
        }) {
            i += 1;
        }
        if comps.get(i).is_some_and(|s| s.starts_with("week-")) {
            i += 1;
        }
    }
    if i >= comps.len() {
        rel
    } else {
        // Return the joined suffix by slicing the original string.
        let mut offset = 0usize;
        for part in &comps[..i] {
            offset += part.len() + 1;
        }
        &rel[offset..]
    }
}

pub(crate) struct SourceFile {
    pub rel: RelPath,
    pub kind: String,
    pub hash: String,
    pub size: u64,
    pub mtime_ns: i64,
    pub date: Option<String>,
    pub date_source: Option<String>,
    pub datetime: Option<String>,
    pub date_key: String,
}

pub(crate) fn collect_sources(library: &Library) -> Result<Vec<SourceFile>> {
    collect_sources_with_progress(library, None)
}

pub(crate) fn collect_sources_with_cache(
    library: &Library,
    cache_dir: &Path,
) -> Result<Vec<SourceFile>> {
    let cache = crate::library_scan::source_cache(library, cache_dir);
    collect_sources_with_progress_cached(library, None, cache.as_ref())
}

#[derive(Debug, Clone)]
pub struct CachedSource {
    pub kind: String,
    pub size: u64,
    pub mtime_ns: i64,
    pub hash: String,
    pub date: Option<String>,
    pub date_source: Option<String>,
    pub datetime: Option<String>,
    pub date_key: String,
}

fn hash_cache() -> &'static Mutex<HashMap<String, CachedSource>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CachedSource>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn snapshot_cache() -> &'static Mutex<HashMap<String, BTreeMap<String, CachedSource>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, BTreeMap<String, CachedSource>>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn library_snapshot(library_id: &str) -> Option<BTreeMap<String, CachedSource>> {
    snapshot_cache()
        .lock()
        .ok()
        .and_then(|map| map.get(library_id).cloned())
}

pub(crate) fn seed_hash_cache(library_id: &str, cache: &BTreeMap<String, CachedSource>) {
    let Ok(mut map) = hash_cache().lock() else {
        return;
    };
    if map.len() + cache.len() > 100_000 {
        map.clear();
    }
    for (rel, entry) in cache {
        map.insert(format!("{library_id}\0{rel}"), entry.clone());
    }
    drop(map);
    if let Ok(mut snapshots) = snapshot_cache().lock() {
        snapshots.insert(library_id.to_string(), cache.clone());
    }
}

pub(crate) fn lookup_hash_cache(
    library_id: &str,
    rel: &str,
    size: u64,
    mtime_ns: i64,
) -> Option<CachedSource> {
    let key = format!("{library_id}\0{rel}");
    hash_cache()
        .lock()
        .ok()
        .and_then(|map| map.get(&key).cloned())
        .filter(|entry| entry.size == size && entry.mtime_ns == mtime_ns)
}

pub(crate) fn collect_sources_with_progress(
    library: &Library,
    progress: Option<&Progress>,
) -> Result<Vec<SourceFile>> {
    collect_sources_with_progress_cached(library, progress, None)
}

pub(crate) fn collect_sources_with_progress_cached(
    library: &Library,
    progress: Option<&Progress>,
    cache: Option<&BTreeMap<String, CachedSource>>,
) -> Result<Vec<SourceFile>> {
    collect_sources_inner(library, progress, cache, false, None)
}

pub(crate) fn collect_index_sources_with_progress_cached(
    library: &Library,
    progress: Option<&Progress>,
    cache: Option<&BTreeMap<String, CachedSource>>,
    exclude_dir: Option<&Path>,
) -> Result<Vec<SourceFile>> {
    collect_sources_inner(library, progress, cache, true, exclude_dir)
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

fn collect_sources_inner(
    library: &Library,
    progress: Option<&Progress>,
    cache: Option<&BTreeMap<String, CachedSource>>,
    include_non_media: bool,
    exclude_dir: Option<&Path>,
) -> Result<Vec<SourceFile>> {
    let exclude_canon = exclude_dir.map(|p| {
        p.canonicalize()
            .unwrap_or_else(|_| crate::fsutil::resolve_existing(p))
    });
    let policy = crate::date_policy::DatePolicy::new(&library.meta().time_zone, None)?;
    let root = library.root();
    struct Pending {
        path: std::path::PathBuf,
        rel: RelPath,
        kind: Option<Kind>,
        size: u64,
        mtime_ns: i64,
    }
    let mut pending = Vec::new();
    if let Some(progress) = progress {
        progress.set_phase("scan", 0, "files");
    }
    let walker = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            let name = entry.file_name().to_string_lossy();
            if name.starts_with('.') {
                return false;
            }
            if entry.file_type().is_symlink() {
                return false;
            }
            if let Some(exclude) = exclude_canon.as_deref()
                && entry.path().starts_with(exclude)
            {
                return false;
            }
            if let Ok(rel) = relative_to(root, entry.path()) {
                if is_protected(&rel) {
                    return false;
                }
            }
            true
        });
    for entry in walker {
        if let Some(progress) = progress {
            progress.check_cancel()?;
        }
        let entry = entry.with_context(|| format!("walk {}", root.display()))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let media_hit = media::classify_path(path);
        if media_hit.is_none() && !include_non_media {
            continue;
        }
        let rel = relative_to(root, path)?;
        if include_non_media {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            if partial_or_clutter(name) {
                continue;
            }
            if rel.parent().is_none() && matches!(name, "dates.plan.json" | "dedup.plan.json") {
                continue;
            }
        }
        let meta = fs::symlink_metadata(path)?;
        if !meta.file_type().is_file() || meta.file_type().is_symlink() {
            continue;
        }
        pending.push(Pending {
            path: path.to_path_buf(),
            rel,
            kind: media_hit.map(|(_, k)| k),
            size: meta.len(),
            mtime_ns: mtime_ns(&meta),
        });
    }
    let library_id = library.meta().library_id.clone();
    let results: Result<Vec<SourceFile>> = pending
        .into_par_iter()
        .map(|p| {
            if let Some(progress) = progress {
                progress.check_cancel()?;
            }
            let memory_key = format!("{}\0{}", library_id, p.rel.as_str());
            let cached = cache
                .and_then(|map| map.get(p.rel.as_str()))
                .filter(|entry| entry.size == p.size && entry.mtime_ns == p.mtime_ns)
                .cloned()
                .or_else(|| {
                    hash_cache()
                        .lock()
                        .ok()
                        .and_then(|map| map.get(&memory_key).cloned())
                        .filter(|entry| entry.size == p.size && entry.mtime_ns == p.mtime_ns)
                });
            let entry = match cached {
                Some(mut entry) => {
                    let date_key = p
                        .kind
                        .map(|_| policy.capture_cache_key(&p.path, entry.date_source.as_deref()))
                        .unwrap_or_default();
                    if entry.date_key != date_key {
                        let capture = match p.kind {
                            Some(kind) => policy.resolve(&p.path, kind),
                            None => crate::date_policy::Capture {
                                date: None,
                                datetime: None,
                                source: None,
                            },
                        };
                        entry.date_key = p
                            .kind
                            .map(|_| policy.capture_cache_key(&p.path, capture.source.as_deref()))
                            .unwrap_or_default();
                        entry.date = capture.date;
                        entry.date_source = capture.source;
                        entry.datetime = capture.datetime;
                    }
                    entry
                }
                None => {
                    // Hash media for duplicate detection. Non-media hashes are
                    // not needed by sort plans and would read huge archives.
                    let hash = if p.kind.is_some() {
                        format!("blake3:{}", crate::scan::hash_file(&p.path)?)
                    } else {
                        String::new()
                    };
                    let capture = match p.kind {
                        Some(kind) => policy.resolve(&p.path, kind),
                        None => crate::date_policy::Capture {
                            date: None,
                            datetime: None,
                            source: None,
                        },
                    };
                    let date_key = p
                        .kind
                        .map(|_| policy.capture_cache_key(&p.path, capture.source.as_deref()))
                        .unwrap_or_default();
                    CachedSource {
                        kind: p
                            .kind
                            .map(|kind| kind.as_str().to_string())
                            .unwrap_or_else(|| "other".to_string()),
                        size: p.size,
                        mtime_ns: p.mtime_ns,
                        hash,
                        date: capture.date,
                        date_source: capture.source,
                        datetime: capture.datetime,
                        date_key,
                    }
                }
            };
            if let Ok(mut map) = hash_cache().lock() {
                if map.len() > 100_000 {
                    map.clear();
                }
                map.insert(memory_key, entry.clone());
            }
            if let Some(progress) = progress {
                progress.inc(1);
            }
            Ok(SourceFile {
                rel: p.rel,
                kind: entry.kind.clone(),
                hash: entry.hash,
                size: p.size,
                mtime_ns: p.mtime_ns,
                date: entry.date,
                date_source: entry.date_source,
                datetime: entry.datetime,
                date_key: entry.date_key,
            })
        })
        .collect();
    let mut files = results?;
    files.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(files)
}

pub fn create_date_plan(
    library: &Library,
    granularity: Granularity,
    layout: Layout,
) -> Result<PlanFile> {
    let revision = library.read_revision()?;
    let library_id = library.meta().library_id.as_str();
    let files = collect_sources(library)?;
    let root_label = library
        .root()
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Library")
        .to_string();

    let mut grouped: BTreeMap<String, Vec<SourceFile>> = BTreeMap::new();
    for file in files {
        let label = date_label(file.date.as_deref(), granularity)?;
        grouped.entry(label).or_default().push(file);
    }

    let mut reserved: HashMap<String, String> = HashMap::new();
    let mut groups = Vec::new();
    let mut items = Vec::new();
    let mut warnings = Vec::new();
    for (label, group_files) in grouped {
        let destination = RelPath::parse(&label)?;
        let gid = group_id(library_id, PlanMode::DateCalendar, &destination, &label);
        for file in group_files {
            let base = match layout {
                Layout::Flat => destination.join(file.rel.file_name())?,
                Layout::Preserve => {
                    let source_under_dates = Some(file.rel.as_str());
                    let tail = match source_under_dates {
                        Some(under) => {
                            let stripped = strip_date_bucket(under);
                            if stripped.starts_with(&format!("{root_label}/")) {
                                stripped.to_string()
                            } else {
                                format!("{root_label}/{stripped}")
                            }
                        }
                        None => format!("{root_label}/{}", file.rel.as_str()),
                    };
                    destination.join(&tail)?
                }
            };
            let src_abs = library.to_absolute(&file.rel);
            let mut dest = base.clone();
            let mut action = PlanAction::Move;
            let mut reason = match file.date_source.as_deref() {
                Some(s) => format!("date.{}", s.to_ascii_lowercase()),
                None => "date.undated".to_string(),
            };
            if layout == Layout::Flat {
                let mut attempt = 0usize;
                loop {
                    let abs = library.to_absolute(&dest);
                    let same_as_source =
                        fsutil::resolve_existing(&abs) == fsutil::resolve_existing(&src_abs);
                    if same_as_source {
                        action = PlanAction::InPlace;
                        break;
                    }
                    if reserved.contains_key(&dest.folded()) || fs::symlink_metadata(&abs).is_ok() {
                        attempt += 1;
                        dest = suffixed(&base, library_id, &file.rel, attempt)?;
                        continue;
                    }
                    break;
                }
            } else {
                let abs = library.to_absolute(&dest);
                let same_as_source =
                    fsutil::resolve_existing(&abs) == fsutil::resolve_existing(&src_abs);
                if same_as_source {
                    action = PlanAction::InPlace;
                } else if reserved.contains_key(&dest.folded()) {
                    action = PlanAction::Blocked;
                    warnings.push(format!("destination blocked: {}", dest));
                } else if fs::symlink_metadata(&abs).is_ok() {
                    if same_content(&abs, &file.hash) {
                        action = PlanAction::Skip;
                        reason = "already_present".to_string();
                    } else {
                        action = PlanAction::Blocked;
                        warnings.push(format!("destination occupied: {}", dest));
                    }
                }
            }
            if !matches!(
                action,
                PlanAction::InPlace | PlanAction::Skip | PlanAction::Blocked
            ) {
                reserved.insert(dest.folded(), file.rel.as_str().to_string());
            }
            let iid = item_id(library_id, &file.rel, &file.hash);
            items.push(PlanItem {
                item_id: iid,
                source: file.rel,
                source_scope: crate::plan::PathScope::Library,
                kind: file.kind,
                content_hash: file.hash,
                size: file.size,
                mtime_ns: file.mtime_ns,
                capture_date: file.date,
                capture_source: file.date_source,
                capture_datetime: None,
                group_id: Some(gid.clone()),
                destination: dest,
                destination_scope: crate::plan::PathScope::Library,
                source_external: None,
                destination_external: None,
                action,
                reason,
                warnings: Vec::new(),
            });
        }
        let count = items
            .iter()
            .filter(|i| i.group_id.as_deref() == Some(gid.as_str()))
            .count();
        groups.push(PlanGroup {
            group_id: gid,
            label,
            destination,
            editable: true,
            mergeable: true,
            item_count: count,
        });
    }
    sorted_groups(&mut groups);
    sorted_items(&mut items);
    warnings.sort();
    warnings.dedup();

    let options = PlanOptions {
        granularity: Some(granularity),
        layout: Some(layout),
        time_zone: Some(library.meta().time_zone.clone()),
        date_source: None,
    };
    let plan = PlanFile::new_sort(
        library_id,
        revision,
        PlanMode::DateCalendar,
        options,
        groups,
        items,
        warnings,
    )?;
    Ok(plan)
}
