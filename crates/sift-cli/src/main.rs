use sift_core::{
    apply, audit, clean, dedup, doctor, eval, fsutil, lock, models, progress, review, run,
    timeline, undo,
};
#[cfg(feature = "semantic")]
use sift_core::{classify, cluster, embed, organize, taxonomy};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use directories::{ProjectDirs, UserDirs};
use serde::Serialize;
use std::path::{Path, PathBuf};

use sift_core::catalog::{Catalog, default_catalog_path};
use sift_core::dedup::Plan;
use sift_core::error::ErrorCode;
use sift_core::progress::{Progress, ProgressMode};
use sift_core::scan::{ScanError, scan_with_out};

#[derive(Parser, Debug)]
#[command(
    name = "sift",
    version,
    about = "Local zero-token photo and video sorter"
)]
struct Cli {
    /// media output root only, for dated moves (default: platform Pictures/sift-sorted)
    #[arg(long, global = true, env = "SIFT_OUT")]
    out: Option<PathBuf>,

    /// state directory for catalog, manifests, journal, review, doctor (default: platform data dir)
    #[arg(long, global = true, env = "SIFT_DATA_DIR")]
    data_dir: Option<PathBuf>,

    /// cache directory for frames and indices (default: platform cache dir)
    #[arg(long, global = true, env = "SIFT_CACHE_DIR")]
    cache_dir: Option<PathBuf>,

    /// catalog sqlite path (overrides <data-dir>/catalog.sqlite)
    #[arg(long, global = true)]
    catalog: Option<PathBuf>,

    /// machine-readable json on stdout
    #[arg(long, global = true)]
    json: bool,

    /// worker threads
    #[arg(long, global = true)]
    jobs: Option<usize>,

    /// local model directory (default: <cache-dir>/models)
    #[arg(long, global = true, env = "SIFT_MODEL_DIR")]
    model_dir: Option<PathBuf>,

    /// progress display on stderr (stdout json stays clean)
    #[arg(long, global = true, value_enum, default_value_t = ProgressMode::Auto)]
    progress: ProgressMode,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// walk roots and index media metadata + content hashes
    Scan {
        #[arg(required = true)]
        roots: Vec<PathBuf>,
    },
    /// show catalog counts
    Status,
    /// deduplication commands
    Dedup {
        #[command(subcommand)]
        command: DedupCommand,
    },
    /// write static HTML review page with side-by-side previews of review-only matches
    Review {
        /// dedup plan manifest; defaults to <data-dir>/manifests/dedup.plan.json
        #[arg(long)]
        plan: Option<PathBuf>,
    },
    /// write a support diagnostics bundle and print environment/root/model checks
    Doctor {
        /// optional model id to check
        #[arg(long)]
        model: Option<String>,
    },
    /// move media into dated folders; dry-run unless --apply; default month
    Dates {
        /// group granularity
        #[arg(long, value_enum, default_value_t = timeline::Granularity::Month)]
        granularity: timeline::Granularity,
        /// move files into <out>/<date-key>/<root-id>/<relative-path>
        #[arg(long)]
        apply: bool,
    },
    /// export audit report (CSV or HTML) from journal and manifests
    Audit {
        /// output format
        #[arg(long, value_enum, default_value = "html")]
        format: audit::AuditFormat,
        /// output file; defaults to <data-dir>/manifests/audit.<csv|html>
        #[arg(long)]
        file: Option<PathBuf>,
    },
    /// one-command workflow: scan, dedup plan, month date sort (dry-run unless --apply)
    Run {
        #[arg(required = true)]
        roots: Vec<PathBuf>,
        /// move files into <out>/<date-key>/<root-id>/<relative-path>
        #[arg(long)]
        apply: bool,
    },
    /// move verified duplicate copies to the OS trash/recycle bin (dry-run unless --apply)
    Clean {
        /// dedup plan manifest; defaults to <data-dir>/manifests/dedup.plan.json
        #[arg(long)]
        plan: Option<PathBuf>,
        /// actually move duplicate copies to trash
        #[arg(long)]
        apply: bool,
    },
    /// measure dedup false-positive and miss rates against a labeled set
    Eval {
        /// directory with media files and labels.json
        #[arg(long)]
        set: PathBuf,
    },
    #[cfg(feature = "semantic")]
    /// experimental: local model files management (network only on fetch)
    Models {
        #[command(subcommand)]
        command: ModelsCommand,
    },
    #[cfg(feature = "semantic")]
    /// experimental: taxonomy config helpers
    Taxonomy {
        #[command(subcommand)]
        command: TaxonomyCommand,
    },
    #[cfg(feature = "semantic")]
    /// experimental: classify embedded media against a taxonomy using prompts/examples
    Classify {
        #[arg(long)]
        taxonomy: PathBuf,
        #[arg(long)]
        model: Option<String>,
    },
    #[cfg(feature = "semantic")]
    /// experimental: copy/hardlink classified media into sorted/<category>/ and _review/unknown/
    Organize {
        #[arg(long)]
        taxonomy: PathBuf,
        #[arg(long)]
        model: Option<String>,
        /// actually create files and journal entries; default is dry-run plan
        #[arg(long)]
        apply: bool,
    },
    /// remove files created by sift (journaled quarantine/dates/organize/cluster copies)
    Undo,
    #[cfg(feature = "semantic")]
    /// experimental: build HNSW index and mutual-neighbor visual clusters
    Cluster {
        #[arg(long)]
        model: Option<String>,
        /// minimum cosine similarity for a neighbor edge
        #[arg(long, default_value_t = 0.80)]
        threshold: f32,
        /// nearest neighbors per vector
        #[arg(long, default_value_t = 10)]
        k: usize,
    },
    #[cfg(feature = "semantic")]
    /// experimental: embed pending images/videos (keyframes) with local vision model; resumable, checkpointed
    Embed {
        #[arg(long)]
        model: Option<String>,
        /// max images this run (useful for samples)
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long, default_value_t = 8)]
        batch_size: usize,
    },
}

#[cfg(feature = "semantic")]
#[derive(Subcommand, Debug)]
enum TaxonomyCommand {
    /// write a starter taxonomy.toml
    Init {
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(long)]
        force: bool,
    },
}

#[cfg(feature = "semantic")]
#[derive(Subcommand, Debug)]
enum ModelsCommand {
    /// download/verify model files into the local model dir
    Fetch {
        #[arg(long)]
        model: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
enum DedupCommand {
    /// compute duplicate groups and write a json plan; no files change
    Plan {
        /// comma or space separated: exact, creation, resized, similar, video
        #[arg(long, value_delimiter = ',', num_args = 1..,
              default_values_t = ["exact".to_string(), "creation".to_string(),
                                  "resized".to_string(), "similar".to_string(),
                                  "video".to_string()])]
        kinds: Vec<String>,
    },
    /// move duplicate copies into <out>/_staging/<op-id>/; originals untouched
    Apply {
        /// plan manifest; defaults to <data-dir>/manifests/dedup.plan.json
        #[arg(long)]
        plan: Option<PathBuf>,
    },
}

#[derive(Serialize)]
struct StatusData {
    #[serde(flatten)]
    catalog: sift_core::catalog::Stats,
    progress: Option<serde_json::Value>,
}

#[derive(Serialize)]
struct Envelope<T: Serialize> {
    command: String,
    version: u32,
    ok: bool,
    errors: Vec<ScanError>,
    data: T,
}

impl<T: Serialize> Envelope<T> {
    fn new(command: &str, data: T, errors: Vec<ScanError>) -> Self {
        Self {
            command: command.into(),
            version: 1,
            ok: errors.is_empty(),
            errors,
            data,
        }
    }
}

fn emit<T: Serialize>(json: bool, env: &Envelope<T>, human: impl FnOnce(&T)) -> Result<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(env)?);
    } else {
        human(&env.data);
        for e in &env.errors {
            eprintln!("error [{}] {}: {}", e.stage, e.path, e.error);
        }
    }
    Ok(())
}

fn default_out() -> Result<PathBuf> {
    if let Some(dirs) = UserDirs::new() {
        if let Some(pictures) = dirs.picture_dir() {
            return Ok(pictures.join("sift-sorted"));
        }
        return Ok(dirs.home_dir().join("Pictures").join("sift-sorted"));
    }
    if let Some(proj) = ProjectDirs::from("", "", "sift") {
        return Ok(proj.data_dir().join("sift-sorted"));
    }
    Ok(Path::new("sift-sorted").to_path_buf())
}

fn default_data_dir() -> PathBuf {
    ProjectDirs::from("", "", "sift")
        .map(|p| p.data_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("sift-data"))
}

fn default_cache_dir() -> PathBuf {
    ProjectDirs::from("", "", "sift")
        .map(|p| p.cache_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("sift-cache"))
}

fn run(cli: Cli) -> Result<()> {
    if let Some(jobs) = cli.jobs {
        if jobs == 0 {
            anyhow::bail!("--jobs must be > 0");
        }
        rayon::ThreadPoolBuilder::new()
            .num_threads(jobs)
            .build_global()?;
    }
    let out = cli.out.clone().map(Ok).unwrap_or_else(default_out)?;
    let data_dir = cli.data_dir.clone().unwrap_or_else(default_data_dir);
    let cache_dir = cli.cache_dir.clone().unwrap_or_else(default_cache_dir);
    let catalog_path = cli
        .catalog
        .clone()
        .unwrap_or_else(|| default_catalog_path(&data_dir));
    let model_base = cli
        .model_dir
        .clone()
        .unwrap_or_else(|| cache_dir.join("models"));
    let status_only = matches!(&cli.command, Command::Status);
    let data_lock = if status_only {
        lock::DataDirLock::try_acquire(&data_dir)?
    } else {
        Some(lock::DataDirLock::acquire(&data_dir)?)
    };
    let mut cat = Catalog::open(&catalog_path)?;
    if data_lock.is_some() {
        match apply::reconcile(&mut cat, &out) {
            Ok(r) if r.adopted + r.failed + r.tmp_removed > 0 => {
                eprintln!(
                    "reconcile: {} journal intents adopted, {} failed, {} temp files removed",
                    r.adopted, r.failed, r.tmp_removed
                );
                for e in &r.errors {
                    eprintln!("reconcile error: {e}");
                }
            }
            Ok(_) => {}
            Err(e) => eprintln!("warning: reconcile failed: {e:#}"),
        }
        apply::repair_journal_jsonl(&cat, &data_dir)?;
    }

    match cli.command {
        Command::Scan { roots } => {
            fsutil::ensure_out_not_covering_roots(&out, &roots)?;
            let progress = Progress::new("scan", &data_dir, cli.progress);
            let (report, errors) = scan_with_out(&mut cat, &roots, &out, cli.jobs, &progress)?;
            progress.finish();
            let manifest = data_dir.join("manifests").join("scan.json");
            fsutil::atomic_write(
                &manifest,
                format!(
                    "{}\n",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "report": &report,
                        "errors": &errors
                    }))?
                )
                .as_bytes(),
            )?;
            let env = Envelope::new("scan", report, errors);
            emit(cli.json, &env, |r| {
                println!(
                    "scanned {} media files ({} images, {} videos): {} hashed, {} reused, {} hardlinked, {} unsupported skipped",
                    r.files_found,
                    r.images,
                    r.videos,
                    r.hashed,
                    r.reused,
                    r.hardlinked,
                    r.skipped_unsupported
                );
            })?;
        }
        Command::Status => {
            let stats = cat.stats()?;
            let active = progress::read_state(&data_dir);
            let data = StatusData {
                catalog: stats,
                progress: active,
            };
            let env = Envelope::new("status", data, Vec::new());
            emit(cli.json, &env, |s| {
                println!(
                    "catalog {}: {} files ({} images, {} videos), {} unique hashes, {} media hashes, {} roots",
                    catalog_path.display(),
                    s.catalog.files,
                    s.catalog.images,
                    s.catalog.videos,
                    s.catalog.unique_hashes,
                    s.catalog.media_hashes,
                    s.catalog.roots
                );
                for m in &s.catalog.models {
                    println!(
                        "  embeddings {}: {} done, {} frames, {} pending",
                        m.model_id, m.embeddings, m.frames, m.pending
                    );
                }
                for c in &s.catalog.classifications {
                    println!(
                        "  classify {} model {} : {} done, {} unknown",
                        &c.taxonomy_hash[..c.taxonomy_hash.len().min(12)],
                        c.model_id,
                        c.count,
                        c.unknown
                    );
                }
                if let Some(p) = &s.progress {
                    let done = p.get("done").and_then(|v| v.as_u64()).unwrap_or(0);
                    let total = p.get("total").and_then(|v| v.as_u64()).unwrap_or(0);
                    let pct = done
                        .checked_mul(100)
                        .and_then(|v| v.checked_div(total))
                        .unwrap_or(0);
                    let rate = p
                        .get("rate_per_sec")
                        .and_then(|v| v.as_f64())
                        .map(|r| format!("{:.1}/s", r))
                        .unwrap_or_else(|| "?".into());
                    let eta = p
                        .get("eta_sec")
                        .and_then(|v| v.as_f64())
                        .map(|e| format!("{}s", e.round()))
                        .unwrap_or_else(|| "?".into());
                    let rss = p
                        .get("rss_bytes")
                        .and_then(|v| v.as_u64())
                        .map(|b| format!("{}MB", b / 1_048_576))
                        .unwrap_or_else(|| "?".into());
                    println!(
                        "  active job: {} {} {}/{} {} {}% rate {} eta {} rss {}",
                        p.get("command").and_then(|v| v.as_str()).unwrap_or("?"),
                        p.get("phase").and_then(|v| v.as_str()).unwrap_or("?"),
                        done,
                        total,
                        p.get("unit").and_then(|v| v.as_str()).unwrap_or(""),
                        pct,
                        rate,
                        eta,
                        rss,
                    );
                }
            })?;
        }
        Command::Dedup {
            command: DedupCommand::Plan { kinds },
        } => {
            let progress = Progress::new("dedup plan", &data_dir, cli.progress);
            let plan = dedup::plan(&mut cat, &kinds, &cache_dir.join("frames"), &progress)?;
            progress.finish();
            let manifest = data_dir.join("manifests").join("dedup.plan.json");
            let body = serde_json::to_string_pretty(&plan)?;
            fsutil::atomic_write(&manifest, format!("{body}\n").as_bytes())?;
            let env = Envelope::new("dedup plan", plan, Vec::new());
            emit(cli.json, &env, |p| {
                println!(
                    "{} duplicate groups, {} removable copies, {} bytes reclaimable, {} errors -> {}",
                    p.groups.len(),
                    p.copies,
                    p.bytes_reclaimable,
                    p.errors.len(),
                    manifest.display()
                );
            })?;
        }
        Command::Dedup {
            command: DedupCommand::Apply { plan },
        } => {
            let roots: Vec<PathBuf> = cat
                .roots()?
                .into_iter()
                .map(|(_, p)| PathBuf::from(p))
                .collect();
            fsutil::ensure_out_not_covering_roots(&out, &roots)?;
            let plan_path =
                plan.unwrap_or_else(|| data_dir.join("manifests").join("dedup.plan.json"));
            let text = std::fs::read_to_string(&plan_path)
                .with_context(|| format!("read plan {}", plan_path.display()))?;
            let parsed: Plan = serde_json::from_str(&text)
                .with_context(|| format!("parse plan {}", plan_path.display()))?;
            let progress = Progress::new("dedup apply", &data_dir, cli.progress);
            let report = apply::apply(&mut cat, &parsed, &out, &data_dir, &progress)?;
            progress.finish();
            let errors: Vec<ScanError> = report
                .errors
                .iter()
                .map(|e| ScanError {
                    code: ErrorCode::classify(&e.error),
                    path: e.path.clone(),
                    stage: e.stage.clone(),
                    error: e.error.clone(),
                })
                .collect();
            let env = Envelope::new("dedup apply", report, errors);
            emit(cli.json, &env, |r| {
                println!(
                    "{} groups: {} moved ({} linked, {} copied cross-volume), {} skipped, {} conflicts, {} bytes",
                    r.groups, r.placed, r.hardlinked, r.copied, r.skipped, r.conflicts, r.bytes
                );
            })?;
        }
        Command::Eval { set } => {
            fsutil::ensure_out_not_covering_roots(&out, std::slice::from_ref(&set))?;
            let progress = Progress::new("eval", &data_dir, cli.progress);
            let report = eval::evaluate(&set, &progress)?;
            progress.finish();
            let manifest = data_dir.join("manifests").join("eval.json");
            fsutil::atomic_write(
                &manifest,
                format!("{}\n", serde_json::to_string_pretty(&report)?).as_bytes(),
            )?;
            let env = Envelope::new("eval", report, Vec::new());
            emit(cli.json, &env, |r| {
                println!(
                    "eval {}: {} files, {} truth items, {} positive pairs, {} negative pairs, {} unlabeled, {} plan errors",
                    r.set,
                    r.files,
                    r.truth_items,
                    r.positive_pairs,
                    r.negative_pairs,
                    r.unlabeled_files,
                    r.plan_errors
                );
                for t in &r.truth {
                    println!(
                        "  truth {:>9}: {:>5} pairs, {:>5} missed ({:.2}%)",
                        t.kind,
                        t.positive_pairs,
                        t.missed_pairs,
                        t.miss_rate * 100.0
                    );
                }
                for p in &r.predicted {
                    let prec = p
                        .precision
                        .map(|v| format!("{:.2}%", v * 100.0))
                        .unwrap_or_else(|| "n/a".into());
                    println!(
                        "  pred  {:>9}: {:>5} groups, {:>5} pairs, {:>5} TP, {:>5} FP, precision {}, fp rate {:.5}%",
                        p.kind,
                        p.groups,
                        p.predicted_pairs,
                        p.true_positive_pairs,
                        p.false_positive_pairs,
                        prec,
                        p.false_positive_rate * 100.0
                    );
                }
                println!(
                    "  overall: detected {}/{} (miss {:.2}%), predicted pairs {} (TP {}, FP {}), precision {}, fp rate {:.5}%",
                    r.detected_pairs,
                    r.positive_pairs,
                    r.miss_rate * 100.0,
                    r.predicted_pairs,
                    r.true_positive_pairs,
                    r.false_positive_pairs,
                    r.precision
                        .map(|v| format!("{:.2}%", v * 100.0))
                        .unwrap_or_else(|| "n/a".into()),
                    r.false_positive_rate * 100.0
                );
            })?;
        }
        Command::Review { plan } => {
            let plan_path =
                plan.unwrap_or_else(|| data_dir.join("manifests").join("dedup.plan.json"));
            let progress = Progress::new("review", &data_dir, cli.progress);
            let report = review::review(
                &review::ReviewOptions {
                    plan: plan_path,
                    state: data_dir.clone(),
                },
                &progress,
            )?;
            progress.finish();
            let env = Envelope::new("review", report, Vec::new());
            emit(cli.json, &env, |r| {
                println!(
                    "review: {} groups, {} copies, {} previews ({} unavailable) -> {}",
                    r.groups, r.copies, r.thumbs_ok, r.thumbs_missing, r.html
                );
                println!(
                    "  download decisions.json from the page and save it to {}",
                    r.decisions_path
                );
            })?;
        }
        Command::Dates { granularity, apply } => {
            let progress = Progress::new("dates", &data_dir, cli.progress);
            let report = timeline::build(&mut cat, &out, &data_dir, granularity, apply, &progress)?;
            progress.finish();
            let errors: Vec<ScanError> = report
                .errors
                .iter()
                .map(|e| ScanError {
                    code: ErrorCode::classify(&e.error),
                    path: e.path.clone(),
                    stage: e.stage.clone(),
                    error: e.error.clone(),
                })
                .collect();
            let env = Envelope::new("dates", report, errors);
            emit(cli.json, &env, |r| {
                println!(
                    "dates ({}) {}: {} files, {} dated, {} undated, {} groups, {} moved ({} copied cross-volume, {} linked), {} skipped, {} dedup skipped, {} errors -> {}",
                    r.granularity,
                    if r.applied { "applied" } else { "dry-run" },
                    r.total_files,
                    r.dated,
                    r.undated,
                    r.groups.len(),
                    r.placed,
                    r.copied,
                    r.hardlinked,
                    r.skipped,
                    r.skipped_dedup,
                    r.errors.len(),
                    r.manifest
                );
                if !r.applied {
                    println!(
                        "  [dry-run; pass --apply to move files into dated folders in {}]",
                        out.display()
                    );
                }
            })?;
        }
        Command::Doctor { model } => {
            let model = model.unwrap_or_else(|| models::default_model.to_string());
            let report =
                doctor::diagnose(&cat, &catalog_path, &out, &data_dir, &model, &model_base)?;
            let env = Envelope::new("doctor", report, Vec::new());
            emit(cli.json, &env, |r| {
                println!("sift {} ({}/{})", r.version, r.os, r.arch);
                println!("  output: {}", r.out);
                println!("  data: {}", r.data_dir);
                for t in &r.tools {
                    println!(
                        "  {}: {}{}",
                        t.name,
                        if t.available { "ok" } else { "missing" },
                        if t.version.is_empty() {
                            String::new()
                        } else {
                            format!(" — {}", t.version)
                        }
                    );
                }
                println!(
                    "  model {}: {}",
                    r.model,
                    if r.model_installed {
                        "installed"
                    } else {
                        "not downloaded"
                    }
                );
                for root in &r.roots {
                    println!(
                        "  root {}: {} ({})",
                        if root.available { "ok" } else { "OFFLINE" },
                        root.path,
                        root.id
                    );
                }
                println!(
                    "  catalog: {} files ({} images, {} videos), {} manifest(s)",
                    r.stats.files,
                    r.stats.images,
                    r.stats.videos,
                    r.manifests.len()
                );
                for w in &r.warnings {
                    println!("  warning: {w}");
                }
                println!("  bundle: {}", r.bundle);
            })?;
        }
        Command::Audit { format, file } => {
            let report = audit::export(&cat, &data_dir, format, file)?;
            let env = Envelope::new("audit", report, Vec::new());
            emit(cli.json, &env, |r| {
                println!(
                    "audit: wrote {} ({} actions, {} manifests) format {}",
                    r.path, r.actions, r.manifests, r.format
                );
            })?;
        }
        Command::Run { roots, apply } => {
            fsutil::ensure_out_not_covering_roots(&out, &roots)?;
            let progress = Progress::new("run", &data_dir, cli.progress);
            let report = run::run(
                &mut cat,
                &run::RunOptions {
                    roots,
                    out: out.clone(),
                    data_dir: data_dir.clone(),
                    cache_dir: cache_dir.clone(),
                    apply,
                },
                &progress,
            )?;
            progress.finish();
            let env = Envelope::new("run", report, Vec::new());
            emit(cli.json, &env, |r| {
                println!(
                    "run {}: {} files scanned ({} images, {} videos), {} duplicate groups / {} copies ({} bytes reclaimable), dates {} files ({} dated, {} undated, {} groups), {} moved ({} copied cross-volume, {} linked), {} skipped, {} dedup skipped",
                    if r.applied { "applied" } else { "dry-run" },
                    r.files_scanned,
                    r.images,
                    r.videos,
                    r.duplicate_groups,
                    r.duplicate_copies,
                    r.bytes_reclaimable,
                    r.total_files,
                    r.dated,
                    r.undated,
                    r.date_groups,
                    r.placed,
                    r.copied,
                    r.hardlinked,
                    r.skipped,
                    r.skipped_dedup
                );
                if !r.applied {
                    println!(
                        "  [dry-run; pass --apply to move files into dated folders in {}]",
                        r.out
                    );
                }
                println!("  manifest: {}", r.dates_manifest);
            })?;
        }
        Command::Clean { plan, apply } => {
            let roots: Vec<PathBuf> = cat
                .roots()?
                .into_iter()
                .map(|(_, p)| PathBuf::from(p))
                .collect();
            fsutil::ensure_out_not_covering_roots(&out, &roots)?;
            let plan_path =
                plan.unwrap_or_else(|| data_dir.join("manifests").join("dedup.plan.json"));
            let progress = Progress::new("clean", &data_dir, cli.progress);
            let report = clean::clean(
                &mut cat,
                &clean::CleanOptions {
                    plan: plan_path,
                    state: data_dir.clone(),
                    apply,
                },
                &progress,
            )?;
            progress.finish();
            let errors: Vec<ScanError> = report
                .errors
                .iter()
                .map(|e| ScanError {
                    code: ErrorCode::classify(&e.error),
                    path: e.path.clone(),
                    stage: e.stage.clone(),
                    error: e.error.clone(),
                })
                .collect();
            let env = Envelope::new("clean", report, errors);
            emit(cli.json, &env, |r| {
                println!(
                    "{} groups: {} planned, {} moved to trash, {} skipped, {} bytes planned, {} bytes moved, {} errors{}",
                    r.groups,
                    r.planned,
                    r.moved,
                    r.skipped,
                    r.bytes_planned,
                    r.bytes_moved,
                    r.errors.len(),
                    if r.applied {
                        ""
                    } else {
                        " [dry-run; pass --apply]"
                    }
                );
            })?;
        }
        #[cfg(feature = "semantic")]
        Command::Models {
            command: ModelsCommand::Fetch { model },
        } => {
            let model = model.unwrap_or_else(|| models::default_model.to_string());
            let progress = Progress::new("models fetch", &data_dir, cli.progress);
            let report = models::fetch(&model_base, &model, &progress)?;
            progress.finish();
            let env = Envelope::new("models fetch", report, Vec::new());
            emit(cli.json, &env, |r| {
                println!(
                    "{}: {} files in {} ({} fetched, {} existing, {} bytes)",
                    r.model, r.files, r.dir, r.fetched, r.existing, r.bytes
                );
            })?;
        }
        #[cfg(feature = "semantic")]
        Command::Taxonomy {
            command: TaxonomyCommand::Init { file, force },
        } => {
            let path = file.unwrap_or_else(|| PathBuf::from("taxonomy.toml"));
            let written = taxonomy::init(&path, force)?;
            let bytes = std::fs::metadata(&written)?.len();
            let data = serde_json::json!({"path": written.to_string_lossy(), "bytes": bytes});
            let env = Envelope::new("taxonomy init", data, Vec::new());
            emit(cli.json, &env, |_| {
                println!("wrote starter taxonomy {}", written.display());
            })?;
        }
        #[cfg(feature = "semantic")]
        Command::Classify { taxonomy, model } => {
            let roots: Vec<PathBuf> = cat
                .roots()?
                .into_iter()
                .map(|(_, p)| PathBuf::from(p))
                .collect();
            fsutil::ensure_out_not_covering_roots(&out, &roots)?;
            let model = model.unwrap_or_else(|| models::default_model.to_string());
            let opts = classify::ClassifyOptions {
                taxonomy,
                model,
                model_dir: model_base,
                frames_dir: cache_dir.join("frames"),
                state: data_dir.clone(),
            };
            let progress = Progress::new("classify", &data_dir, cli.progress);
            let report = classify::classify(&mut cat, &opts, &progress)?;
            progress.finish();
            let errors: Vec<ScanError> = report
                .errors
                .iter()
                .map(|e| ScanError {
                    code: ErrorCode::classify(&e.error),
                    path: e.path.clone(),
                    stage: e.stage.clone(),
                    error: e.error.clone(),
                })
                .collect();
            let env = Envelope::new("classify", report, errors);
            emit(cli.json, &env, |r| {
                let accepted: usize = r
                    .counts
                    .iter()
                    .filter(|(k, _)| k.as_str() != "unknown")
                    .map(|(_, v)| *v)
                    .sum();
                println!(
                    "{}: {} classified ({} pending, {} already), {} accepted, {} unknown, {} ms",
                    r.model,
                    r.classified,
                    r.pending,
                    r.already_classified,
                    accepted,
                    r.unknown,
                    r.elapsed_ms
                );
            })?;
        }
        #[cfg(feature = "semantic")]
        Command::Organize {
            taxonomy,
            model,
            apply,
        } => {
            let roots: Vec<PathBuf> = cat
                .roots()?
                .into_iter()
                .map(|(_, p)| PathBuf::from(p))
                .collect();
            fsutil::ensure_out_not_covering_roots(&out, &roots)?;
            let model = model.unwrap_or_else(|| models::default_model.to_string());
            let opts = organize::OrganizeOptions {
                taxonomy,
                model,
                out: out.clone(),
                state: data_dir.clone(),
                apply,
            };
            let progress = Progress::new("organize", &data_dir, cli.progress);
            let report = organize::organize(&mut cat, &opts, &progress)?;
            progress.finish();
            let errors: Vec<ScanError> = report
                .errors
                .iter()
                .map(|e| ScanError {
                    code: ErrorCode::classify(&e.error),
                    path: e.path.clone(),
                    stage: e.stage.clone(),
                    error: e.error.clone(),
                })
                .collect();
            let env = Envelope::new("organize", report, errors);
            emit(cli.json, &env, |r| {
                println!(
                    "{}: {} classified hashes ({} unknown), {} files planned, {} placed ({} copied, {} hardlinked), {} skipped, {} dedup copies skipped, {} errors{}",
                    r.model,
                    r.classified_hashes,
                    r.unknown_hashes,
                    r.planned_files,
                    r.placed,
                    r.copied,
                    r.hardlinked,
                    r.skipped,
                    r.skipped_dedup,
                    r.errors.len(),
                    if r.applied {
                        ""
                    } else {
                        " [dry-run; pass --apply]"
                    }
                );
            })?;
        }
        Command::Undo => {
            let progress = Progress::new("undo", &data_dir, cli.progress);
            let report = undo::undo(&mut cat, &out, &data_dir, &progress)?;
            progress.finish();
            let errors: Vec<ScanError> = report
                .errors
                .iter()
                .map(|e| ScanError {
                    code: ErrorCode::classify(&e.error),
                    path: e.path.clone(),
                    stage: e.stage.clone(),
                    error: e.error.clone(),
                })
                .collect();
            let env = Envelope::new("undo", report, errors);
            emit(cli.json, &env, |r| {
                println!(
                    "removed {} sift-created files, restored {} files, {} skipped, {} errors in {} ms",
                    r.removed,
                    r.restored,
                    r.skipped,
                    r.errors.len(),
                    r.elapsed_ms
                );
            })?;
        }
        #[cfg(feature = "semantic")]
        Command::Cluster {
            model,
            threshold,
            k,
        } => {
            let roots: Vec<PathBuf> = cat
                .roots()?
                .into_iter()
                .map(|(_, p)| PathBuf::from(p))
                .collect();
            fsutil::ensure_out_not_covering_roots(&out, &roots)?;
            let model = model.unwrap_or_else(|| models::default_model.to_string());
            let opts = cluster::ClusterOptions {
                model,
                k,
                threshold,
                out: out.clone(),
                state: data_dir.clone(),
                cache_dir: cache_dir.clone(),
            };
            let progress = Progress::new("cluster", &data_dir, cli.progress);
            let report = cluster::cluster(&mut cat, &opts, &progress)?;
            progress.finish();
            let errors: Vec<ScanError> = report
                .errors
                .iter()
                .map(|e| ScanError {
                    code: ErrorCode::classify(&e.error),
                    path: e.path.clone(),
                    stage: e.stage.clone(),
                    error: e.error.clone(),
                })
                .collect();
            let env = Envelope::new("cluster", report, errors);
            emit(cli.json, &env, |r| {
                println!(
                    "{}: {} vectors, {} clusters ({} clustered, {} singletons), {} copied, {} hardlinked, {} skipped in {} ms",
                    r.model,
                    r.vectors,
                    r.clusters.len(),
                    r.clustered_vectors,
                    r.singletons,
                    r.copied + r.hardlinked,
                    r.hardlinked,
                    r.skipped,
                    r.elapsed_ms
                );
            })?;
        }
        #[cfg(feature = "semantic")]
        Command::Embed {
            model,
            limit,
            batch_size,
        } => {
            let roots: Vec<PathBuf> = cat
                .roots()?
                .into_iter()
                .map(|(_, p)| PathBuf::from(p))
                .collect();
            fsutil::ensure_out_not_covering_roots(&out, &roots)?;
            let model = model.unwrap_or_else(|| models::default_model.to_string());
            let opts = embed::EmbedOptions {
                model,
                model_dir: model_base,
                frames_dir: cache_dir.join("frames"),
                state: data_dir.clone(),
                limit,
                batch_size,
            };
            let progress = Progress::new("embed", &data_dir, cli.progress);
            let report = embed::embed(&mut cat, &opts, &progress)?;
            progress.finish();
            let errors: Vec<ScanError> = report
                .errors
                .iter()
                .map(|e| ScanError {
                    code: ErrorCode::classify(&e.error),
                    path: e.path.clone(),
                    stage: e.stage.clone(),
                    error: e.error.clone(),
                })
                .collect();
            let env = Envelope::new("embed", report, errors);
            emit(cli.json, &env, |r| {
                println!(
                    "{}: {} embedded ({} images, {} videos / {} frames) in {} ms ({} attempted, {} pending of {}, {} failed, {} skipped missing)",
                    r.model,
                    r.embedded,
                    r.images_embedded,
                    r.videos_embedded,
                    r.frames_embedded,
                    r.elapsed_ms,
                    r.attempted,
                    r.pending,
                    r.total_media,
                    r.failed,
                    r.skipped_missing
                );
            })?;
        }
    }
    Ok(())
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}
