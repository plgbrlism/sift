use anyhow::{Result, bail};
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::apply::{journal_finish, journal_start_with_op_id, locate, new_op_id, place};
use crate::catalog::Catalog;
use crate::dedup::Plan;
use crate::error::{ErrorCode, ErrorRecord, error_code};
use crate::progress::Progress;
use crate::taxonomy;

pub type OrganizeError = ErrorRecord;

#[derive(Debug, Serialize)]
pub struct OrganizeItem {
    pub hash: String,
    pub category: String,
    pub output: String,
    pub src: String,
    pub dst: String,
    pub action: String,
    pub status: String,
}

#[derive(Debug, Serialize)]
pub struct OrganizeReport {
    pub taxonomy: String,
    pub taxonomy_hash: String,
    pub model: String,
    pub applied: bool,
    pub classified_hashes: usize,
    pub unknown_hashes: usize,
    pub planned_files: usize,
    pub placed: usize,
    pub copied: usize,
    pub hardlinked: usize,
    pub skipped: usize,
    pub skipped_dedup: usize,
    pub errors: Vec<OrganizeError>,
    pub items: Vec<OrganizeItem>,
    pub elapsed_ms: u128,
}

pub struct OrganizeOptions {
    pub taxonomy: PathBuf,
    pub model: String,
    pub out: PathBuf,
    pub state: PathBuf,
    pub apply: bool,
}

pub fn organize(
    cat: &mut Catalog,
    opts: &OrganizeOptions,
    progress: &Progress,
) -> Result<OrganizeReport> {
    let start = Instant::now();
    progress.check_cancel()?;
    let tax = taxonomy::load(&opts.taxonomy)?;
    let classifications = cat.load_classifications(&tax.hash, &opts.model)?;
    if classifications.is_empty() {
        bail!(
            "no classifications for taxonomy {} and model {}; run `sift classify --taxonomy {}` first",
            opts.taxonomy.display(),
            opts.model,
            opts.taxonomy.display()
        );
    }
    let out = crate::fsutil::resolve_existing(&opts.out);
    let mut paths = cat.paths_by_hash()?;
    for ps in paths.values_mut() {
        ps.retain(|p| !Path::new(p).starts_with(&out));
    }
    let roots = cat.roots()?;
    let plan_opt: Option<Plan> =
        match fs::read_to_string(opts.state.join("manifests").join("dedup.plan.json")) {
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
    let decisions_path = opts.state.join("manifests").join("review.decisions.json");
    if decisions_path.is_file() {
        let Some(plan) = &plan_opt else {
            bail!(
                "{} exists but manifests/dedup.plan.json is missing or invalid; run `sift dedup plan` and regenerate review first",
                decisions_path.display()
            );
        };
        dedup_copies.extend(crate::review::approved_copies(&decisions_path, plan)?);
    }
    let total_paths: u64 = classifications
        .iter()
        .filter_map(|(hash, _, _, _, _)| paths.get(hash))
        .flat_map(|ps| ps.iter())
        .filter(|p| !dedup_copies.contains(*p))
        .count() as u64;
    progress.set_phase(
        if opts.apply { "organize" } else { "plan" },
        total_paths,
        "files",
    );
    let mut report = OrganizeReport {
        taxonomy: opts.taxonomy.to_string_lossy().into_owned(),
        taxonomy_hash: tax.hash.clone(),
        model: opts.model.clone(),
        applied: opts.apply,
        classified_hashes: classifications.len(),
        unknown_hashes: 0,
        planned_files: 0,
        placed: 0,
        copied: 0,
        hardlinked: 0,
        skipped: 0,
        skipped_dedup: 0,
        errors: Vec::new(),
        items: Vec::new(),
        elapsed_ms: 0,
    };

    let mut synced_dirs: HashSet<PathBuf> = HashSet::new();
    let run_op_id = new_op_id();
    for (hash, category, _score, _margin, _source) in &classifications {
        let is_unknown = category == "unknown";
        let (output, dest_base) = if is_unknown {
            report.unknown_hashes += 1;
            ("unknown".to_string(), out.join("Tags").join("Unknown"))
        } else {
            let Some(cat_cfg) = tax.categories.iter().find(|c| &c.name == category) else {
                report.errors.push(OrganizeError::new(
                    ErrorCode::InvalidInput,
                    "category",
                    hash.clone(),
                    format!("category {category:?} not found in taxonomy"),
                ));
                continue;
            };
            (
                cat_cfg.output.clone(),
                out.join("Tags").join(&cat_cfg.output),
            )
        };
        let Some(hash_paths) = paths.get(hash) else {
            report.errors.push(OrganizeError::new(
                ErrorCode::NotFound,
                "paths",
                hash.clone(),
                "no file paths for hash",
            ));
            continue;
        };
        for src_path in hash_paths {
            if dedup_copies.contains(src_path) {
                report.skipped_dedup += 1;
                continue;
            }
            progress.inc(1);
            report.planned_files += 1;
            let src = Path::new(src_path);
            let Some((root_id, rel)) = locate(&roots, src_path) else {
                report.errors.push(OrganizeError::new(
                    ErrorCode::NotFound,
                    "root",
                    src_path.clone(),
                    "no scan root matches this path",
                ));
                continue;
            };
            let dst = dest_base.join(root_id).join(&rel);
            let dst_str = dst.to_string_lossy().into_owned();
            if !src.exists() {
                report.errors.push(OrganizeError::new(
                    ErrorCode::SourceMissing,
                    "missing",
                    src_path.clone(),
                    "source file not found",
                ));
                continue;
            }
            if dst.exists() {
                report.skipped += 1;
                report.items.push(OrganizeItem {
                    hash: hash.clone(),
                    category: category.clone(),
                    output: output.clone(),
                    src: src_path.clone(),
                    dst: dst_str,
                    action: "skipped".into(),
                    status: "skipped_exists".into(),
                });
                continue;
            }
            if !opts.apply {
                report.items.push(OrganizeItem {
                    hash: hash.clone(),
                    category: category.clone(),
                    output: output.clone(),
                    src: src_path.clone(),
                    dst: dst_str,
                    action: "planned".into(),
                    status: "planned".into(),
                });
                continue;
            }
            let op = format!("organize:{category}");
            let op_id = run_op_id.clone();
            let jid = match journal_start_with_op_id(cat, &op_id, &op, src_path, &dst_str, hash) {
                Ok(id) => id,
                Err(e) => {
                    report.errors.push(OrganizeError::new(
                        error_code(&e),
                        "journal_intent",
                        src_path.clone(),
                        format!("{e:#}"),
                    ));
                    continue;
                }
            };
            match place(src, &dst) {
                Ok(action) => {
                    if let Some(parent) = dst.parent() {
                        synced_dirs.insert(parent.to_path_buf());
                    }
                    if action == "hardlinked" {
                        report.hardlinked += 1;
                    } else {
                        report.copied += 1;
                    }
                    report.placed += 1;
                    if let Err(e) = journal_finish(
                        cat,
                        &opts.state,
                        jid,
                        &op_id,
                        &op,
                        category,
                        src_path,
                        &dst_str,
                        hash,
                        "ok",
                    ) {
                        report.errors.push(OrganizeError::new(
                            error_code(&e),
                            "journal_finish",
                            src_path.clone(),
                            format!("{e:#}"),
                        ));
                    }
                    report.items.push(OrganizeItem {
                        hash: hash.clone(),
                        category: category.clone(),
                        output: output.clone(),
                        src: src_path.clone(),
                        dst: dst_str,
                        action: action.into(),
                        status: "placed".into(),
                    });
                }
                Err(e) => {
                    let _ = journal_finish(
                        cat,
                        &opts.state,
                        jid,
                        &op_id,
                        &op,
                        category,
                        src_path,
                        &dst_str,
                        hash,
                        "failed",
                    );
                    report.errors.push(OrganizeError::new(
                        error_code(&e),
                        "place",
                        src_path.clone(),
                        format!("{e:#}"),
                    ));
                }
            }
        }
    }

    report.elapsed_ms = start.elapsed().as_millis();
    crate::fsutil::sync_dirs(&synced_dirs)?;
    let manifest = opts.state.join("manifests").join("organize.json");
    crate::fsutil::atomic_write(
        &manifest,
        format!("{}\n", serde_json::to_string_pretty(&report)?).as_bytes(),
    )?;
    Ok(report)
}
