use anyhow::{Result, bail};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::Instant;

use crate::apply::locate;
use crate::catalog::Catalog;
use crate::dates;
use crate::dedup::Plan;
use crate::error::ErrorCode;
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

#[derive(Debug, Serialize)]
pub struct TimelineError {
    pub code: ErrorCode,
    pub path: String,
    pub stage: String,
    pub error: String,
}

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
    pub count: usize,
    pub bytes: i64,
    pub items: Vec<TimelineItem>,
}

#[derive(Debug, Serialize)]
pub struct TimelineReport {
    pub granularity: String,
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
    TimelineError {
        code: e.code,
        path: e.path,
        stage: e.stage,
        error: e.error,
    }
}

pub fn build(
    cat: &mut Catalog,
    out: &Path,
    state: &Path,
    granularity: Granularity,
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
    let mut dedup_copies: HashSet<String> = match &plan_opt {
        Some(plan) => plan
            .groups
            .iter()
            .filter(|g| !g.review_only)
            .flat_map(|g| g.copies.iter().map(|c| c.path.clone()))
            .collect(),
        None => HashSet::new(),
    };
    let decisions_path = state.join("manifests").join("review.decisions.json");
    if decisions_path.is_file() {
        let Some(plan) = &plan_opt else {
            bail!(
                "{} exists but manifests/dedup.plan.json is missing; run `sift dedup plan` first",
                decisions_path.display()
            );
        };
        dedup_copies.extend(crate::review::approved_copies(&decisions_path, plan)?);
    }
    let roots = cat.roots()?;
    let files = cat.dated_media()?;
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
                    Granularity::Week => dates::iso_week(date).unwrap_or_else(|| "undated".into()),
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
        groups.push(TimelineGroup {
            key,
            count: items.len(),
            bytes,
            items,
        });
    }
    groups.sort_by(|a, b| b.key.cmp(&a.key));
    if let Some(items) = undated_items {
        groups.push(TimelineGroup {
            key: "undated".into(),
            count: items.len(),
            bytes: items.iter().map(|i| i.size).sum(),
            items,
        });
    }

    let total_files = dated + undated;
    let mut report = TimelineReport {
        granularity: granularity.as_str().into(),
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
    for mut group in groups {
        let key = group.key.clone();
        let mut kept = Vec::with_capacity(group.items.len());
        for mut item in group.items {
            progress.inc(1);
            let src = Path::new(&item.path);
            let Some((root_id, rel)) = locate(&roots, &item.path) else {
                report.errors.push(TimelineError {
                    code: ErrorCode::NotFound,
                    path: item.path.clone(),
                    stage: "root".into(),
                    error: "no scan root matches this path".into(),
                });
                continue;
            };
            let key_label = if key == "undated" {
                "Undated"
            } else {
                key.as_str()
            };
            let dst = out.join("Dates").join(key_label).join(root_id).join(&rel);
            item.dst = dst.to_string_lossy().into_owned();
            if !src.exists() {
                report.errors.push(TimelineError {
                    code: ErrorCode::SourceMissing,
                    path: item.path.clone(),
                    stage: "missing".into(),
                    error: "source file not found".into(),
                });
                continue;
            }
            if dst.exists() {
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
