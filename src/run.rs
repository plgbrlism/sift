use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::catalog::Catalog;
use crate::classify::{self, ClassifyOptions};
use crate::cluster::{self, ClusterOptions};
use crate::dedup;
use crate::embed::{self, EmbedOptions};
use crate::fsutil;
use crate::models;
use crate::organize::{self, OrganizeOptions};
use crate::progress::Progress;
use crate::scan::scan_with_out;
use crate::taxonomy;

#[derive(Debug, Serialize)]
pub struct RunReport {
    pub applied: bool,
    pub out: String,
    pub model: String,
    pub model_dir: String,
    pub model_fetched: bool,
    pub taxonomy: String,
    pub taxonomy_created: bool,
    pub roots: Vec<String>,
    pub files_scanned: usize,
    pub images: usize,
    pub videos: usize,
    pub scan_errors: usize,
    pub duplicate_groups: usize,
    pub duplicate_copies: usize,
    pub bytes_reclaimable: i64,
    pub dedup_errors: usize,
    pub embedded: usize,
    pub embed_failed: usize,
    pub pending_after_embed: usize,
    pub clusters: usize,
    pub clustered_vectors: usize,
    pub classified: usize,
    pub unknown: usize,
    pub organize_planned: usize,
    pub organize_placed: usize,
    pub organize_copied: usize,
    pub organize_hardlinked: usize,
    pub organize_skipped: usize,
    pub organize_errors: usize,
    pub elapsed_ms: u128,
}

pub struct RunOptions {
    pub roots: Vec<PathBuf>,
    pub out: PathBuf,
    pub model: String,
    pub model_dir: PathBuf,
    pub taxonomy: Option<PathBuf>,
    pub allow_research_model: bool,
    pub fetch_model: bool,
    pub apply: bool,
}

/// Use the user taxonomy if given, else `<out>/taxonomy.toml`; create it from the
/// bundled starter when absent so a first run needs no TOML.
pub(crate) fn resolve_taxonomy(out: &Path, explicit: Option<&Path>) -> Result<(PathBuf, bool)> {
    if let Some(path) = explicit {
        if !path.is_file() {
            bail!("taxonomy file not found: {}", path.display());
        }
        return Ok((path.to_path_buf(), false));
    }
    let path = out.join("taxonomy.toml");
    if path.is_file() {
        return Ok((path, false));
    }
    taxonomy::init(&path, false)?;
    Ok((path, true))
}

/// One-command workflow: scan -> dedup plan -> model check/fetch -> embed ->
/// cluster -> classify with starter taxonomy -> organize (dry-run or apply).
pub fn run(cat: &mut Catalog, opts: &RunOptions, progress: &Progress) -> Result<RunReport> {
    let start = Instant::now();
    if opts.roots.is_empty() {
        bail!("run needs at least one scan root");
    }
    fsutil::ensure_out_outside_roots(&opts.out, &opts.roots)?;
    models::check_usable(&opts.model, opts.allow_research_model)?;

    let mut model_fetched = false;
    if let Err(check) = models::ensure_model(&opts.model_dir, &opts.model) {
        if !opts.fetch_model {
            bail!(
                "{check:#}\nre-run with --fetch-model to download it now (default SigLIP2 SO400M is ~4.6 GB), or run `sift models fetch --model {}` first",
                opts.model
            );
        }
        models::fetch(
            &opts.model_dir,
            &opts.model,
            opts.allow_research_model,
            progress,
        )?;
        model_fetched = true;
    }

    let (taxonomy_path, taxonomy_created) = resolve_taxonomy(&opts.out, opts.taxonomy.as_deref())?;
    taxonomy::load(&taxonomy_path)?;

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

    let embed_report = embed::embed(
        cat,
        &EmbedOptions {
            model: opts.model.clone(),
            model_dir: opts.model_dir.clone(),
            frames_dir: frames_dir.clone(),
            out: opts.out.clone(),
            limit: None,
            batch_size: 4,
        },
        progress,
    )
    .context("embed")?;

    let cluster_report = cluster::cluster(
        cat,
        &ClusterOptions {
            model: opts.model.clone(),
            k: 10,
            threshold: 0.80,
            out: opts.out.clone(),
        },
        progress,
    )
    .context("cluster")?;

    let classify_report = classify::classify(
        cat,
        &ClassifyOptions {
            taxonomy: taxonomy_path.clone(),
            model: opts.model.clone(),
            model_dir: opts.model_dir.clone(),
            frames_dir,
            out: opts.out.clone(),
        },
        progress,
    )
    .context("classify")?;

    let organize_plan = organize::organize(
        cat,
        &OrganizeOptions {
            taxonomy: taxonomy_path.clone(),
            model: opts.model.clone(),
            out: opts.out.clone(),
            apply: false,
        },
        progress,
    )
    .context("organize plan")?;

    let organize_apply = if opts.apply {
        Some(
            organize::organize(
                cat,
                &OrganizeOptions {
                    taxonomy: taxonomy_path.clone(),
                    model: opts.model.clone(),
                    out: opts.out.clone(),
                    apply: true,
                },
                progress,
            )
            .context("organize apply")?,
        )
    } else {
        None
    };

    let (organize_placed, organize_copied, organize_hardlinked) = match &organize_apply {
        Some(r) => (r.placed, r.copied, r.hardlinked),
        None => (0, 0, 0),
    };
    let organize_errors = match &organize_apply {
        Some(r) => r.errors.len(),
        None => organize_plan.errors.len(),
    };

    let report = RunReport {
        applied: opts.apply,
        out: opts.out.to_string_lossy().into_owned(),
        model: opts.model.clone(),
        model_dir: opts.model_dir.to_string_lossy().into_owned(),
        model_fetched,
        taxonomy: taxonomy_path.to_string_lossy().into_owned(),
        taxonomy_created,
        roots: opts.roots.iter().map(|r| r.display().to_string()).collect(),
        files_scanned: scan_report.files_found,
        images: scan_report.images,
        videos: scan_report.videos,
        scan_errors: scan_errs.len(),
        duplicate_groups: plan.groups.len(),
        duplicate_copies: plan.copies,
        bytes_reclaimable: plan.bytes_reclaimable,
        dedup_errors: plan.errors.len(),
        embedded: embed_report.embedded,
        embed_failed: embed_report.failed,
        pending_after_embed: embed_report.pending,
        clusters: cluster_report.clusters.len(),
        clustered_vectors: cluster_report.clustered_vectors,
        classified: classify_report.classified,
        unknown: classify_report.unknown,
        organize_planned: organize_plan.planned_files,
        organize_placed,
        organize_copied,
        organize_hardlinked,
        organize_skipped: organize_plan.skipped + organize_plan.skipped_dedup,
        organize_errors,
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
    fn resolve_taxonomy_bootstraps_starter_and_reuses_it() {
        let dir = tmpdir("tax");
        let out = dir.join("out");
        let (p, created) = resolve_taxonomy(&out, None).unwrap();
        assert!(created);
        assert_eq!(p, out.join("taxonomy.toml"));
        assert!(p.is_file());
        assert!(taxonomy::load(&p).is_ok());

        let custom =
            "version = 1\n\n[[categories]]\nname = \"mine\"\nprompts = [\"a photo of x\"]\n";
        fs::write(&p, custom).unwrap();
        let (p2, created2) = resolve_taxonomy(&out, None).unwrap();
        assert!(!created2);
        assert_eq!(p2, p);
        assert_eq!(fs::read_to_string(&p2).unwrap(), custom);

        let explicit = dir.join("custom.toml");
        fs::write(&explicit, custom).unwrap();
        let (p3, created3) = resolve_taxonomy(&out, Some(&explicit)).unwrap();
        assert!(!created3);
        assert_eq!(p3, explicit);
        assert!(resolve_taxonomy(&out, Some(&dir.join("missing.toml"))).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn run_guides_missing_model_before_scanning() {
        let dir = tmpdir("model");
        let root = dir.join("root");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.jpg"), b"x").unwrap();
        let out = dir.join("out");
        let mut cat = Catalog::open(&out.join(".sift").join("catalog.sqlite")).unwrap();
        let opts = RunOptions {
            roots: vec![root],
            out: out.clone(),
            model: models::default_model.to_string(),
            model_dir: dir.join("models"),
            taxonomy: None,
            allow_research_model: false,
            fetch_model: false,
            apply: false,
        };
        let err = run(&mut cat, &opts, &Progress::noop())
            .unwrap_err()
            .to_string();
        assert!(err.contains("--fetch-model"), "{err}");
        assert!(err.contains("not ready"), "{err}");
        assert!(!out.join("manifests").join("run.json").exists());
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
            model: models::default_model.to_string(),
            model_dir: dir.join("models"),
            taxonomy: None,
            allow_research_model: false,
            fetch_model: false,
            apply: false,
        };
        let err = run(&mut cat, &opts, &Progress::noop())
            .unwrap_err()
            .to_string();
        assert!(err.contains("overlaps scan root"), "{err}");
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }
}
