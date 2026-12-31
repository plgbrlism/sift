use anyhow::{Context, Result, bail};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;
use unicode_normalization::UnicodeNormalization;
use walkdir::WalkDir;

use crate::dates;
use crate::error::{ErrorCode, coded};
use crate::fsutil;
use crate::library::Library;
use crate::media;
use crate::paths::{RelPath, is_protected, relative_to};
use crate::plan::{
    Granularity, Layout, PlanAction, PlanFile, PlanGroup, PlanItem, PlanMode, PlanOptions,
    group_id, item_id, sorted_groups, sorted_items,
};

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

fn date_label(date: Option<&str>, granularity: Granularity) -> Result<String> {
    let Some(date) = date else {
        return Ok("Undated".to_string());
    };
    match granularity {
        Granularity::Year => Ok(date[..4].to_string()),
        Granularity::Month => Ok(date[..7].to_string()),
        Granularity::Week => dates::week_of_month_parts(date)
            .map(|(year, month, week)| format!("{year:04}-{month:02}/week-{week}"))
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
}

pub(crate) fn collect_sources(library: &Library) -> Result<Vec<SourceFile>> {
    let policy = crate::date_policy::DatePolicy::new(&library.meta().time_zone, None)?;
    let root = library.root();
    let mut files = Vec::new();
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
            if let Ok(rel) = relative_to(root, entry.path()) {
                if is_protected(&rel) {
                    return false;
                }
                if rel.starts_with("Sift") {
                    return rel.as_str() == "Sift" || rel.starts_with("Sift/Dates");
                }
            }
            true
        });
    for entry in walker {
        let entry = entry.with_context(|| format!("walk {}", root.display()))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let Some((_ext, kind)) = media::classify_path(path) else {
            continue;
        };
        let rel = relative_to(root, path)?;
        let meta = fs::symlink_metadata(path)?;
        if !meta.file_type().is_file() || meta.file_type().is_symlink() {
            continue;
        }
        let hash = format!("blake3:{}", crate::scan::hash_file(path)?);
        let capture = policy.resolve(path, kind);
        files.push(SourceFile {
            rel,
            kind: kind.as_str().to_string(),
            hash,
            size: meta.len(),
            mtime_ns: mtime_ns(&meta),
            date: capture.date,
            date_source: capture.source,
        });
    }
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
        let destination = RelPath::parse(&format!("Sift/Dates/{label}"))?;
        let gid = group_id(library_id, PlanMode::DateCalendar, &destination, &label);
        for file in group_files {
            let base = match layout {
                Layout::Flat => destination.join(file.rel.file_name())?,
                Layout::Preserve => {
                    let source_under_dates = file.rel.as_str().strip_prefix("Sift/Dates/");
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
        day_names: BTreeMap::new(),
        gap_hours: None,
        min_files: None,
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

fn clean_day_name(prefix: &str, raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let mut cleaned: String = cleaned.nfc().collect();
    cleaned = cleaned
        .trim_start_matches(' ')
        .trim_end_matches(['.', ' '])
        .to_string();
    if cleaned.is_empty() {
        return prefix.to_string();
    }
    let stem = cleaned.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if cleaned.starts_with('.') || reserved {
        cleaned.insert(0, '_');
    }
    let max_cp = 100usize.saturating_sub(prefix.chars().count() + 1);
    let max_bytes = 200usize.saturating_sub(prefix.len() + 1);
    let mut cut = String::new();
    for c in cleaned.chars() {
        if cut.chars().count() >= max_cp || cut.len() + c.len_utf8() > max_bytes {
            break;
        }
        cut.push(c);
    }
    while cut
        .chars()
        .last()
        .is_some_and(|c| matches!(c as u32, 0x0300..=0x036f | 0x1ab0..=0x1aff | 0x20d0..=0x20ff | 0xfe00..=0xfe0f | 0x200d))
    {
        cut.pop();
    }
    let cut = cut.trim_end_matches(['.', ' ']);
    if cut.is_empty() {
        prefix.to_string()
    } else {
        format!("{prefix} {cut}")
    }
}

fn existing_day_folder(library: &Library, month_rel: &RelPath, prefix: &str) -> Option<String> {
    let dir = library.to_absolute(month_rel);
    let mut names: Vec<String> = fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| {
            let folded: String = name.nfc().collect::<String>().to_lowercase();
            let prefix: String = prefix.nfc().collect::<String>().to_lowercase();
            folded == prefix || folded.starts_with(&format!("{prefix} "))
        })
        .collect();
    names.sort();
    names.into_iter().next()
}

#[allow(clippy::too_many_arguments)]
fn push_flat_group(
    library: &Library,
    library_id: &str,
    mode: PlanMode,
    label: String,
    destination: RelPath,
    group_files: Vec<SourceFile>,
    reserved: &mut HashMap<String, String>,
    groups: &mut Vec<PlanGroup>,
    items: &mut Vec<PlanItem>,
) -> Result<()> {
    let gid = group_id(library_id, mode, &destination, &label);
    for file in group_files {
        let base = destination.join(file.rel.file_name())?;
        let src_abs = library.to_absolute(&file.rel);
        let mut dest = base.clone();
        let mut action = PlanAction::Move;
        let reason = match file.date_source.as_deref() {
            Some(s) => format!("date.{}", s.to_ascii_lowercase()),
            None => "date.undated".to_string(),
        };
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
        if action == PlanAction::Move {
            reserved.insert(dest.folded(), file.rel.as_str().to_string());
        }
        items.push(PlanItem {
            item_id: item_id(library_id, &file.rel, &file.hash),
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
    Ok(())
}

pub fn create_smart_days_plan(
    library: &Library,
    layout: Layout,
    day_names: BTreeMap<String, String>,
) -> Result<PlanFile> {
    if layout != Layout::Flat {
        bail!(coded(
            ErrorCode::InvalidInput,
            "Busy days supports only flat layout in 1.0"
        ));
    }
    let revision = library.read_revision()?;
    let library_id = library.meta().library_id.clone();
    let files = collect_sources(library)?;
    let mut by_date: BTreeMap<Option<String>, Vec<SourceFile>> = BTreeMap::new();
    for file in files {
        by_date.entry(file.date.clone()).or_default().push(file);
    }
    let mut destinations: BTreeMap<String, (String, RelPath, Vec<SourceFile>)> = BTreeMap::new();
    let mut used_day_names = BTreeMap::new();
    for (date, group_files) in by_date {
        let Some(date) = date else {
            let dest = RelPath::parse("Sift/Dates/SmartDays/No Date")?;
            destinations
                .entry(dest.as_str().to_string())
                .or_insert_with(|| ("No Date".to_string(), dest, Vec::new()))
                .2
                .extend(group_files);
            continue;
        };
        let (year, month, day) = dates::parse_ymd(&date).ok_or_else(|| {
            coded(
                ErrorCode::InvalidInput,
                format!("invalid capture date {date}"),
            )
        })?;
        let month_folder = format!("{year:04}/{:02}-{}", month, MONTHS[(month - 1) as usize]);
        let month_rel = RelPath::parse(&format!("Sift/Dates/SmartDays/{month_folder}"))?;
        let prefix = format!("{day:02}-{month:02}-{year:04}");
        let existing = existing_day_folder(library, &month_rel, &prefix);
        let photos = group_files.iter().filter(|f| f.kind == "image").count();
        let (folder, label) = if let Some(name) = existing {
            let dest = month_rel.join(&name)?;
            (dest, name)
        } else if group_files.len() >= 3 {
            let folder_name = if photos >= 11
                && let Some(raw) = day_names.get(&date)
                && !raw.trim().is_empty()
            {
                used_day_names.insert(date.clone(), raw.clone());
                clean_day_name(&prefix, raw)
            } else {
                prefix.clone()
            };
            let dest = month_rel.join(&folder_name)?;
            (dest, folder_name)
        } else {
            (
                month_rel.clone(),
                format!("{year:04}/{:02}-{}", month, MONTHS[(month - 1) as usize]),
            )
        };
        destinations
            .entry(folder.as_str().to_string())
            .or_insert_with(|| (label, folder, Vec::new()))
            .2
            .extend(group_files);
    }
    let mut warnings = Vec::new();
    for (date, name) in &day_names {
        if dates::parse_ymd(date).is_none() {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!("invalid --day-name date: {date}")
            ));
        }
        if !used_day_names.contains_key(date) && !name.trim().is_empty() {
            warnings.push(format!("day-name ignored for non-busy date {date}"));
        }
    }
    let mut reserved = HashMap::new();
    let mut groups = Vec::new();
    let mut items = Vec::new();
    for (_key, (label, destination, group_files)) in destinations {
        push_flat_group(
            library,
            &library_id,
            PlanMode::DateSmartDays,
            label,
            destination,
            group_files,
            &mut reserved,
            &mut groups,
            &mut items,
        )?;
    }
    sorted_groups(&mut groups);
    sorted_items(&mut items);
    warnings.sort();
    warnings.dedup();
    let options = PlanOptions {
        granularity: None,
        layout: Some(Layout::Flat),
        time_zone: Some(library.meta().time_zone.clone()),
        day_names,
        gap_hours: None,
        min_files: None,
        date_source: None,
    };
    PlanFile::new_sort(
        &library_id,
        revision,
        PlanMode::DateSmartDays,
        options,
        groups,
        items,
        warnings,
    )
}

#[allow(dead_code)]
fn ensure_parent(path: &Path) -> Result<()> {
    fsutil::create_parent(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_day_names_are_cleaned_and_bounded() {
        assert_eq!(clean_day_name("11-12-2025", "CON..."), "11-12-2025 _CON");
        assert_eq!(clean_day_name("11-12-2025", " a/b:c "), "11-12-2025 a_b_c");
        assert_eq!(clean_day_name("11-12-2025", ""), "11-12-2025");
        let unicode = clean_day_name("11-12-2025", "বাংলা😀");
        assert!(unicode.contains("বাংলা😀"));
        let long = "😀".repeat(200);
        let cut = clean_day_name("11-12-2025", &long);
        assert!(cut.chars().count() <= 100);
        assert!(cut.len() <= 200);
    }
}
