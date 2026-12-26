use anyhow::{Result, bail};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::apply::locate;
use crate::catalog::Catalog;
use crate::dates;
use crate::dedup::Plan;
use crate::error::{ErrorCode, ErrorRecord};
use crate::fsutil;
use crate::mover::{self, MoveError, MoveRequest};
use crate::progress::Progress;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Granularity {
    Year,
    Month,
    Week,
}

impl Granularity {
    pub fn as_str(self) -> &'static str {
        match self {
            Granularity::Year => "year",
            Granularity::Month => "month",
            Granularity::Week => "week",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Layout {
    /// File basename directly in the date folder.
    #[default]
    Flat,
    /// Keep <source-folder>/<relative-path> below the date folder.
    Preserve,
}

impl Layout {
    pub fn as_str(self) -> &'static str {
        match self {
            Layout::Flat => "flat",
            Layout::Preserve => "preserve",
        }
    }
}

pub type TimelineError = ErrorRecord;

#[derive(Debug, Serialize)]
pub struct TimelineItem {
    pub hash: String,
    pub path: String,
    pub kind: String,
    pub size: i64,
    pub taken_at: Option<String>,
    pub taken_src: String,
    pub dst: String,
    pub action: String,
    pub status: String,
}

#[derive(Debug, Serialize)]
pub struct TimelineGroup {
    pub key: String,
    pub label: String,
    pub count: usize,
    pub bytes: i64,
    pub items: Vec<TimelineItem>,
}

#[derive(Debug, Serialize)]
pub struct TimelineReport {
    pub granularity: String,
    pub layout: String,
    pub applied: bool,
    pub total_files: usize,
    pub dated: usize,
    pub undated: usize,
    pub sources: BTreeMap<String, usize>,
    pub placed: usize,
    pub copied: usize,
    pub hardlinked: usize,
    pub skipped: usize,
    pub skipped_dedup: usize,
    pub groups: Vec<TimelineGroup>,
    pub errors: Vec<TimelineError>,
    pub manifest: String,
    pub elapsed_ms: u128,
}

fn timeline_error(e: MoveError) -> TimelineError {
    e
}

fn group_label(key: &str, granularity: Granularity, representative: Option<&str>) -> String {
    if key == "undated" {
        return "Undated".to_string();
    }
    let Some(date) = representative else {
        return key.to_string();
    };
    match granularity {
        Granularity::Year => date[..4].to_string(),
        Granularity::Month => dates::month_label_for_date(date).unwrap_or_else(|| key.to_string()),
        Granularity::Week => dates::week_of_month_parts(date)
            .and_then(|(year, month, week)| {
                dates::month_label(year, month)
                    .map(|month_label| format!("{month_label}/week-{week:02}"))
            })
            .unwrap_or_else(|| key.to_string()),
    }
}

fn short_source_hash(root_id: &str, rel: &Path) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(root_id.as_bytes());
    hasher.update(b"\0");
    hasher.update(rel.to_string_lossy().as_bytes());
    hasher.finalize().to_hex()[..8].to_string()
}

fn suffixed_name(path: &Path, root_id: &str, rel: &Path, attempt: usize) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let extension = path.extension().map(|e| e.to_string_lossy().into_owned());
    let tag = short_source_hash(root_id, rel);
    let name = if attempt <= 1 {
        match &extension {
            Some(ext) => format!("{stem}-{tag}.{ext}"),
            None => format!("{stem}-{tag}"),
        }
    } else {
        match &extension {
            Some(ext) => format!("{stem}-{tag}-{attempt}.{ext}"),
            None => format!("{stem}-{tag}-{attempt}"),
        }
    };
    match path.parent() {
        Some(parent) => parent.join(name),
        None => PathBuf::from(name),
    }
}

fn destination_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

fn same_content(path: &Path, expected_hash: &str) -> bool {
    path.is_file() && crate::scan::hash_file(path).is_ok_and(|hash| hash == expected_hash)
}

pub fn build(
    cat: &mut Catalog,
    out: &Path,
    state: &Path,
    granularity: Granularity,
    layout: Layout,
    apply: bool,
    progress: &Progress,
) -> Result<TimelineReport> {
    let start = Instant::now();
    progress.check_cancel()?;
    let plan_opt: Option<Plan> =
        match fs::read_to_string(state.join("manifests").join("dedup.plan.json")) {
            Ok(text) => serde_json::from_str::<Plan>(&text).ok(),
            Err(_) => None,
        };
    let decisions_path = state.join("manifests").join("review.decisions.json");
    let dedup_copies: HashSet<String> = match &plan_opt {
        Some(plan) => {
            let decisions = crate::review::load_decisions(&decisions_path, plan)?;
            crate::review::ActionPolicy::new(plan, decisions.as_ref()).removable_paths()
        }
        None if decisions_path.is_file() => {
            bail!(
                "{} exists but manifests/dedup.plan.json is missing; run `sift dedup plan` first",
                decisions_path.display()
            );
        }
        None => HashSet::new(),
    };
    let out = fsutil::resolve_existing(out);
    let roots = cat.roots()?;
    let files: Vec<_> = cat
        .dated_media()?
        .into_iter()
        .filter(|f| !Path::new(&f.path).starts_with(&out))
        .collect();
    progress.set_phase("group", files.len() as u64, "files");
    let mut dated = 0usize;
    let mut undated = 0usize;
    let mut skipped_dedup = 0usize;
    let mut sources: BTreeMap<String, usize> = BTreeMap::new();
    let mut buckets: BTreeMap<String, Vec<TimelineItem>> = BTreeMap::new();
    for file in files {
        progress.check_cancel()?;
        progress.inc(1);
        if dedup_copies.contains(&file.path) {
            skipped_dedup += 1;
            continue;
        }
        let date = file
            .taken_at
            .as_deref()
            .filter(|d| dates::parse_ymd(d).is_some());
        let key = match date {
            Some(date) => {
                dated += 1;
                if !file.taken_src.is_empty() && file.taken_src != "none" {
                    *sources.entry(file.taken_src.clone()).or_default() += 1;
                }
                match granularity {
                    Granularity::Year => date[..4].to_string(),
                    Granularity::Month => date[..7].to_string(),
                    Granularity::Week => {
                        dates::week_of_month_key(date).unwrap_or_else(|| "undated".into())
                    }
                }
            }
            None => {
                undated += 1;
                "undated".to_string()
            }
        };
        buckets.entry(key).or_default().push(TimelineItem {
            hash: file.hash,
            path: file.path,
            kind: file.kind,
            size: file.size,
            taken_at: file.taken_at,
            taken_src: file.taken_src,
            dst: String::new(),
            action: String::new(),
            status: String::new(),
        });
    }

    let mut groups: Vec<TimelineGroup> = Vec::new();
    let mut undated_items: Option<Vec<TimelineItem>> = None;
    for (key, mut items) in buckets {
        if key == "undated" {
            items.sort_by(|a, b| a.path.cmp(&b.path));
            undated_items = Some(items);
            continue;
        }
        items.sort_by(|a, b| {
            a.taken_at
                .cmp(&b.taken_at)
                .then_with(|| a.path.cmp(&b.path))
        });
        let bytes = items.iter().map(|i| i.size).sum();
        let label = group_label(
            &key,
            granularity,
            items.first().and_then(|item| item.taken_at.as_deref()),
        );
        groups.push(TimelineGroup {
            key,
            label,
            count: items.len(),
            bytes,
            items,
        });
    }
    groups.sort_by(|a, b| b.key.cmp(&a.key));
    if let Some(items) = undated_items {
        groups.push(TimelineGroup {
            key: "undated".into(),
            label: "Undated".into(),
            count: items.len(),
            bytes: items.iter().map(|i| i.size).sum(),
            items,
        });
    }

    let total_files = dated + undated;
    let mut report = TimelineReport {
        granularity: granularity.as_str().into(),
        layout: layout.as_str().into(),
        applied: apply,
        total_files,
        dated,
        undated,
        sources,
        placed: 0,
        copied: 0,
        hardlinked: 0,
        skipped: 0,
        skipped_dedup,
        groups: Vec::new(),
        errors: Vec::new(),
        manifest: state
            .join("manifests")
            .join("dates.json")
            .to_string_lossy()
            .into_owned(),
        elapsed_ms: 0,
    };

    progress.set_phase(
        if apply { "dates" } else { "plan" },
        total_files as u64,
        "files",
    );
    let mut requests: Vec<MoveRequest> = Vec::new();
    let mut reserved: HashMap<String, String> = HashMap::new();
    for mut group in groups {
        let key = group.key.clone();
        let label = group.label.clone();
        let mut kept = Vec::with_capacity(group.items.len());
        for mut item in group.items {
            progress.inc(1);
            let src = Path::new(&item.path);
            let Some((root_id, rel)) = locate(&roots, &item.path) else {
                report.errors.push(TimelineError::new(
                    ErrorCode::NotFound,
                    "root",
                    item.path.clone(),
                    "no scan root matches this path",
                ));
                continue;
            };
            let date_dir = out.join("Dates").join(&label);
            let base_dst = match layout {
                Layout::Flat => match rel.file_name() {
                    Some(name) => date_dir.join(name),
                    None => date_dir.join(&rel),
                },
                Layout::Preserve => date_dir.join(&root_id).join(&rel),
            };
            if !src.exists() {
                item.dst = base_dst.to_string_lossy().into_owned();
                report.errors.push(TimelineError::new(
                    ErrorCode::SourceMissing,
                    "missing",
                    item.path.clone(),
                    "source file not found",
                ));
                continue;
            }

            let mut dst = base_dst.clone();
            let mut already_present = false;
            match layout {
                Layout::Flat => {
                    let mut attempt = 0usize;
                    loop {
                        if reserved.contains_key(&destination_key(&dst)) {
                            attempt += 1;
                            dst = suffixed_name(&base_dst, &root_id, &rel, attempt);
                            continue;
                        }
                        match fs::symlink_metadata(&dst) {
                            Ok(_) if same_content(&dst, &item.hash) => {
                                already_present = true;
                                break;
                            }
                            Ok(_) => {
                                attempt += 1;
                                dst = suffixed_name(&base_dst, &root_id, &rel, attempt);
                                continue;
                            }
                            Err(_) => break,
                        }
                    }
                    if !already_present {
                        reserved.insert(destination_key(&dst), item.path.clone());
                    }
                }
                Layout::Preserve => {
                    if reserved.contains_key(&destination_key(&dst))
                        || fs::symlink_metadata(&dst).is_ok()
                    {
                        already_present = true;
                    } else {
                        reserved.insert(destination_key(&dst), item.path.clone());
                    }
                }
            }
            item.dst = dst.to_string_lossy().into_owned();
            if already_present {
                report.skipped += 1;
                item.action = "skipped".into();
                item.status = "skipped_exists".into();
                kept.push(item);
                continue;
            }
            if !apply {
                item.action = "planned".into();
                item.status = "planned".into();
                kept.push(item);
                continue;
            }
            requests.push(MoveRequest {
                op: format!("move:dates:{key}"),
                kind: key.clone(),
                src: src.to_path_buf(),
                dst: dst.clone(),
                expected_hash: item.hash.clone(),
            });
            item.action = "move".into();
            item.status = "pending".into();
            kept.push(item);
        }
        group.count = kept.len();
        group.bytes = kept.iter().map(|i| i.size).sum();
        group.items = kept;
        if !group.items.is_empty() {
            report.groups.push(group);
        }
    }

    if apply && !requests.is_empty() {
        progress.check_cancel()?;
        let move_report = mover::execute_moves(cat, state, &requests, progress)?;
        report.placed = move_report.moved;
        report.copied = move_report.items.iter().filter(|i| i.via == "copy").count();
        report.hardlinked = move_report
            .items
            .iter()
            .filter(|i| i.status == "moved" && i.via == "move")
            .count();
        report
            .errors
            .extend(move_report.errors.into_iter().map(timeline_error));
        let mut by_dst: HashMap<String, (String, String)> = HashMap::new();
        for item in move_report.items {
            by_dst.insert(item.dst, (item.status, item.via));
        }
        for group in &mut report.groups {
            for item in &mut group.items {
                if item.status == "pending" {
                    match by_dst.get(&item.dst) {
                        Some((status, via)) if status == "moved" => {
                            item.action = via.clone();
                            item.status = "placed".into();
                        }
                        _ => {
                            item.action = "failed".into();
                            item.status = "error".into();
                        }
                    }
                }
            }
        }
    }

    report.elapsed_ms = start.elapsed().as_millis();
    let manifest = state.join("manifests").join("dates.json");
    fsutil::atomic_write(
        &manifest,
        format!("{}\n", serde_json::to_string_pretty(&report)?).as_bytes(),
    )?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_labels_use_readable_month_and_nested_week() {
        assert_eq!(
            group_label("2026-01", Granularity::Month, Some("2026-01-15")),
            "2026-01-january"
        );
        assert_eq!(
            group_label("2025-12-W05", Granularity::Week, Some("2025-12-29")),
            "2025-12-december/week-05"
        );
        assert_eq!(
            group_label("2026-01-W01", Granularity::Week, Some("2026-01-04")),
            "2026-01-january/week-01"
        );
        assert_eq!(
            group_label("2026-01-W05", Granularity::Week, Some("2026-01-29")),
            "2026-01-january/week-05"
        );
        assert_eq!(
            group_label("2026", Granularity::Year, Some("2026-02-01")),
            "2026"
        );
        assert_eq!(group_label("undated", Granularity::Month, None), "Undated");
    }

    #[test]
    fn flat_collision_names_are_deterministic() {
        let base = Path::new("/out/Dates/2026-01-january/IMG_1.jpg");
        let rel = Path::new("a/IMG_1.jpg");
        let first = suffixed_name(base, "root-a", rel, 1);
        let second = suffixed_name(base, "root-a", rel, 2);
        assert_eq!(first, suffixed_name(base, "root-a", rel, 1));
        assert_ne!(first, second);
        assert!(
            first
                .to_string_lossy()
                .contains(&format!("-{}", short_source_hash("root-a", rel)))
        );
        assert!(first.to_string_lossy().ends_with(".jpg"));
        assert!(second.to_string_lossy().contains("-2.jpg"));
    }
}
