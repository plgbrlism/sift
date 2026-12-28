use anyhow::{Result, bail};
use serde::Serialize;
use std::path::PathBuf;
use std::time::Instant;

use crate::catalog::Catalog;
use crate::dedup;
use crate::fsutil;
use crate::progress::Progress;
use crate::scan::scan_with_out;
use crate::timeline::{self, Granularity, Layout};

#[derive(Debug, Serialize)]
pub struct RunReport {
    pub applied: bool,
    pub granularity: String,
    pub layout: String,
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
    pub placed: usize,
    pub copied: usize,
    pub hardlinked: usize,
    pub skipped: usize,
    pub skipped_dedup: usize,
    pub rebucketed: usize,
    pub already_sorted: usize,
    pub dates_manifest: String,
    pub plan_manifest: String,
    pub plan_digest: String,
    pub elapsed_ms: u128,
}

pub struct RunOptions {
    pub roots: Vec<PathBuf>,
    pub out: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub apply: bool,
    pub granularity: Granularity,
    pub layout: Layout,
    pub managed_out: bool,
    pub root_filter: Option<PathBuf>,
}

/// One-command workflow: scan -> dedup plan -> week date sort (dry-run unless apply).
pub fn run(cat: &mut Catalog, opts: &RunOptions, progress: &Progress) -> Result<RunReport> {
    let start = Instant::now();
    progress.check_cancel()?;
    if opts.roots.is_empty() {
        bail!("run needs at least one scan root");
    }
    fsutil::ensure_out_not_covering_roots(&opts.out, &opts.roots)?;

    let (scan_report, scan_errs) = scan_with_out(cat, &opts.roots, &opts.out, None, progress)?;
    let scan_manifest = opts.data_dir.join("manifests").join("scan.json");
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

    let frames_dir = opts.cache_dir.join("frames");
    let kinds: Vec<String> = vec!["exact".to_string()];
    let plan = dedup::plan_excluding_out(cat, &kinds, &frames_dir, &opts.out, progress)?;
    let plan_manifest = opts.data_dir.join("manifests").join("dedup.plan.json");
    fsutil::atomic_write(
        &plan_manifest,
        format!("{}\n", serde_json::to_string_pretty(&plan)?).as_bytes(),
    )?;

    let dates = timeline::build_with_options(
        cat,
        &timeline::TimelineOptions {
            out: &opts.out,
            state: &opts.data_dir,
            granularity: opts.granularity,
            layout: opts.layout,
            apply: opts.apply,
            root_filter: opts.root_filter.as_deref(),
            managed_out: opts.managed_out,
            expected_digest: None,
        },
        progress,
    )?;

    let report = RunReport {
        applied: opts.apply,
        granularity: opts.granularity.as_str().into(),
        layout: dates.layout.clone(),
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
        placed: dates.placed,
        copied: dates.copied,
        hardlinked: dates.hardlinked,
        skipped: dates.skipped,
        skipped_dedup: dates.skipped_dedup,
        rebucketed: dates.rebucketed,
        already_sorted: dates.already_sorted,
        dates_manifest: dates.manifest,
        plan_manifest: dates.plan_manifest,
        plan_digest: dates.plan_digest,
        elapsed_ms: start.elapsed().as_millis(),
    };
    let manifest = opts.data_dir.join("manifests").join("run.json");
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
    fn run_scans_dedups_and_plans_date_sort_without_a_model() {
        let dir = tmpdir("dates");
        let root = dir.join("root");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("IMG_20240101_011233.jpg"), b"x").unwrap();
        let out = dir.join("out");
        let state = dir.join("state");
        let cache = dir.join("cache");
        let mut cat = Catalog::open(&state.join("catalog.sqlite")).unwrap();
        let opts = RunOptions {
            roots: vec![root],
            out: out.clone(),
            data_dir: state.clone(),
            cache_dir: cache,
            apply: false,
            granularity: Granularity::Week,
            layout: Layout::Flat,
            managed_out: false,
            root_filter: None,
        };
        let report = run(&mut cat, &opts, &Progress::noop()).unwrap();
        assert_eq!(report.files_scanned, 1);
        assert_eq!(report.dated, 1);
        assert_eq!(report.date_groups, 1);
        assert_eq!(report.placed, 0);
        assert!(state.join("manifests").join("run.json").is_file());
        assert!(state.join("manifests").join("dates.json").is_file());
        assert!(!out.exists());
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn run_apply_moves_into_dated_folder_and_undo_restores() {
        let dir = tmpdir("apply");
        let root = dir.join("root");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("IMG_20240101_011233.jpg"), b"x").unwrap();
        let out = dir.join("out");
        let state = dir.join("state");
        let cache = dir.join("cache");
        let mut cat = Catalog::open(&state.join("catalog.sqlite")).unwrap();
        let opts = RunOptions {
            roots: vec![root.clone()],
            out: out.clone(),
            data_dir: state.clone(),
            cache_dir: cache,
            apply: true,
            granularity: Granularity::Week,
            layout: Layout::Flat,
            managed_out: false,
            root_filter: None,
        };
        let report = run(&mut cat, &opts, &Progress::noop()).unwrap();
        assert_eq!(report.placed, 1);
        let placed: Vec<_> = walkdir::WalkDir::new(&out)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_file())
            .collect();
        assert_eq!(placed.len(), 1);
        assert!(
            placed[0]
                .path()
                .starts_with(out.join("Dates").join("2024-01").join("week-1"))
        );
        assert_eq!(
            placed[0].path().parent(),
            Some(out.join("Dates").join("2024-01").join("week-1").as_path())
        );
        assert_eq!(fs::read(placed[0].path()).unwrap(), b"x");
        assert!(!out.join("manifests").exists());
        let u = crate::undo::undo(&mut cat, &out, &state, &Progress::noop()).unwrap();
        assert_eq!(u.restored, 1);
        assert!(root.join("IMG_20240101_011233.jpg").exists());
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn run_rejects_root_inside_out() {
        let dir = tmpdir("overlap");
        let root = dir.join("root");
        fs::create_dir_all(&root).unwrap();
        let mut cat = Catalog::open(&dir.join("state").join("cat.sqlite")).unwrap();
        let opts = RunOptions {
            roots: vec![root.clone()],
            out: dir.clone(),
            data_dir: dir.join("state"),
            cache_dir: dir.join("cache"),
            apply: true,
            granularity: Granularity::Week,
            layout: Layout::Flat,
            managed_out: false,
            root_filter: None,
        };
        let err = run(&mut cat, &opts, &Progress::noop())
            .unwrap_err()
            .to_string();
        assert!(err.contains("inside output root"), "{err}");
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }
}
