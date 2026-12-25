use anyhow::{Result, bail};
use serde::Serialize;
use std::path::PathBuf;
use std::time::Instant;

use crate::catalog::Catalog;
use crate::dedup;
use crate::fsutil;
use crate::progress::Progress;
use crate::scan::scan_with_out;
use crate::timeline::{self, Granularity};

#[derive(Debug, Serialize)]
pub struct RunReport {
    pub out: String,
    pub roots: Vec<String>,
    pub files_scanned: usize,
    pub images: usize,
    pub videos: usize,
    pub scan_errors: usize,
    pub duplicate_groups: usize,
    pub duplicate_copies: usize,
    pub bytes_reclaimable: i64,
    pub dedup_errors: usize,
    pub total_files: usize,
    pub dated: usize,
    pub undated: usize,
    pub date_groups: usize,
    pub dates_html: String,
    pub elapsed_ms: u128,
}

pub struct RunOptions {
    pub roots: Vec<PathBuf>,
    pub out: PathBuf,
}

/// One-command workflow: scan -> dedup plan -> month date view. No model needed.
pub fn run(cat: &mut Catalog, opts: &RunOptions, progress: &Progress) -> Result<RunReport> {
    let start = Instant::now();
    if opts.roots.is_empty() {
        bail!("run needs at least one scan root");
    }
    fsutil::ensure_out_outside_roots(&opts.out, &opts.roots)?;

    let (scan_report, scan_errs) = scan_with_out(cat, &opts.roots, &opts.out, None, progress)?;
    let scan_manifest = opts.out.join("manifests").join("scan.json");
    fsutil::atomic_write(
        &scan_manifest,
        format!(
            "{}\n",
            serde_json::to_string_pretty(&serde_json::json!({
                "report": &scan_report,
                "errors": &scan_errs
            }))?
        )
        .as_bytes(),
    )?;

    let frames_dir = opts.out.join(".sift").join("frames");
    let kinds: Vec<String> = ["exact", "creation", "resized", "similar", "video"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let plan = dedup::plan(cat, &kinds, &frames_dir, progress)?;
    let plan_manifest = opts.out.join("manifests").join("dedup.plan.json");
    fsutil::atomic_write(
        &plan_manifest,
        format!("{}\n", serde_json::to_string_pretty(&plan)?).as_bytes(),
    )?;

    let dates = timeline::build(cat, &opts.out, Granularity::Month, progress)?;

    let report = RunReport {
        out: opts.out.to_string_lossy().into_owned(),
        roots: opts.roots.iter().map(|r| r.display().to_string()).collect(),
        files_scanned: scan_report.files_found,
        images: scan_report.images,
        videos: scan_report.videos,
        scan_errors: scan_errs.len(),
        duplicate_groups: plan.groups.len(),
        duplicate_copies: plan.copies,
        bytes_reclaimable: plan.bytes_reclaimable,
        dedup_errors: plan.errors.len(),
        total_files: dates.total_files,
        dated: dates.dated,
        undated: dates.undated,
        date_groups: dates.groups.len(),
        dates_html: dates.html,
        elapsed_ms: start.elapsed().as_millis(),
    };
    let manifest = opts.out.join("manifests").join("run.json");
    fsutil::atomic_write(
        &manifest,
        format!("{}\n", serde_json::to_string_pretty(&report)?).as_bytes(),
    )?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress::Progress;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmpdir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sift-run-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn run_scans_dedups_and_builds_date_view_without_a_model() {
        let dir = tmpdir("dates");
        let root = dir.join("root");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("IMG_20240101_011233.jpg"), b"x").unwrap();
        // Not a valid image: hashing succeeds, date extraction falls back to filename.
        let out = dir.join("out");
        let mut cat = Catalog::open(&out.join(".sift").join("catalog.sqlite")).unwrap();
        let opts = RunOptions {
            roots: vec![root],
            out: out.clone(),
        };
        let report = run(&mut cat, &opts, &Progress::noop()).unwrap();
        assert_eq!(report.files_scanned, 1);
        assert_eq!(report.dated, 1);
        assert_eq!(report.date_groups, 1);
        assert!(out.join("manifests").join("run.json").is_file());
        assert!(out.join("manifests").join("dates.json").is_file());
        assert!(out.join("dates").join("index.html").is_file());
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn run_rejects_out_inside_root() {
        let dir = tmpdir("overlap");
        let root = dir.join("root");
        fs::create_dir_all(&root).unwrap();
        let mut cat = Catalog::open(&dir.join("cat.sqlite")).unwrap();
        let opts = RunOptions {
            roots: vec![root.clone()],
            out: root.join("out"),
        };
        let err = run(&mut cat, &opts, &Progress::noop())
            .unwrap_err()
            .to_string();
        assert!(err.contains("overlaps scan root"), "{err}");
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }
}
