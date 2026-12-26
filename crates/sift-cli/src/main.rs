use sift_core::{apply, audit, lock, progress, timeline};

use anyhow::Result;
use clap::Parser;
use directories::{ProjectDirs, UserDirs};
use serde::Serialize;
use std::path::{Path, PathBuf};

use sift_core::catalog::{Catalog, default_catalog_path};
use sift_core::error::{ErrorCode, ErrorRecord, error_code};
use sift_core::progress::{CancelToken, Progress, ProgressMode};
use sift_core::service::{CoreConfig, Engine};

const ENVELOPE_SCHEMA_VERSION: u32 = 1;
const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");
const EXIT_OK: i32 = 0;
const EXIT_ERROR: i32 = 1;
const EXIT_USAGE: i32 = 2;
const EXIT_PARTIAL: i32 = 3;
const EXIT_CONFLICT: i32 = 4;
const EXIT_CANCELLED: i32 = 130;

mod cli;
use cli::*;

impl From<CliProgressMode> for ProgressMode {
    fn from(value: CliProgressMode) -> Self {
        match value {
            CliProgressMode::Auto => ProgressMode::Auto,
            CliProgressMode::Always => ProgressMode::Always,
            CliProgressMode::Never => ProgressMode::Never,
        }
    }
}

impl From<CliGranularity> for timeline::Granularity {
    fn from(value: CliGranularity) -> Self {
        match value {
            CliGranularity::Year => timeline::Granularity::Year,
            CliGranularity::Month => timeline::Granularity::Month,
            CliGranularity::Week => timeline::Granularity::Week,
        }
    }
}

impl From<CliLayout> for timeline::Layout {
    fn from(value: CliLayout) -> Self {
        match value {
            CliLayout::Flat => timeline::Layout::Flat,
            CliLayout::Preserve => timeline::Layout::Preserve,
        }
    }
}

impl From<CliAuditFormat> for audit::AuditFormat {
    fn from(value: CliAuditFormat) -> Self {
        match value {
            CliAuditFormat::Csv => audit::AuditFormat::Csv,
            CliAuditFormat::Html => audit::AuditFormat::Html,
        }
    }
}

impl Cli {
    pub fn command_name(&self) -> &'static str {
        match &self.command {
            Command::Scan { .. } => "scan",
            Command::Status => "status",
            Command::Dedup { command } => match command {
                DedupCommand::Plan { .. } => "dedup plan",
                DedupCommand::Apply { .. } => "dedup apply",
            },
            Command::Review { command } => match command {
                ReviewCommand::List { .. } => "review list",
                ReviewCommand::Keep { .. } | ReviewCommand::Remove { .. } => "review update",
            },
            Command::Doctor { .. } => "doctor",
            Command::Dates { .. } => "dates",
            Command::Audit { .. } => "audit",
            Command::Run { .. } => "run",
            Command::Clean { .. } => "clean",
            Command::Eval { .. } => "eval",
            #[cfg(feature = "semantic")]
            Command::Models { .. } => "models fetch",
            #[cfg(feature = "semantic")]
            Command::Taxonomy { .. } => "taxonomy init",
            #[cfg(feature = "semantic")]
            Command::Classify { .. } => "classify",
            #[cfg(feature = "semantic")]
            Command::Organize { .. } => "organize",
            Command::Undo { .. } => "undo",
            #[cfg(feature = "semantic")]
            Command::Cluster { .. } => "cluster",
            #[cfg(feature = "semantic")]
            Command::Embed { .. } => "embed",
        }
    }
}

#[derive(Serialize)]
struct StatusData {
    #[serde(flatten)]
    catalog: sift_core::catalog::Stats,
    progress: Option<serde_json::Value>,
}

static OP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn new_cli_op_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = OP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("op-{}-{}-{}", std::process::id(), nanos, seq)
}

#[derive(Serialize)]
struct Envelope<T: Serialize> {
    schema_version: u32,
    cli_version: &'static str,
    command: String,
    operation_id: String,
    ok: bool,
    partial: bool,
    errors: Vec<ErrorRecord>,
    warnings: Vec<String>,
    data: T,
}

impl<T: Serialize> Envelope<T> {
    fn new(command: &str, data: T, errors: Vec<ErrorRecord>) -> Self {
        let partial = !errors.is_empty();
        Self {
            schema_version: ENVELOPE_SCHEMA_VERSION,
            cli_version: CLI_VERSION,
            command: command.into(),
            operation_id: new_cli_op_id(),
            ok: errors.is_empty(),
            partial,
            errors,
            warnings: Vec::new(),
            data,
        }
    }

    fn with_warnings(mut self, warnings: Vec<String>) -> Self {
        self.warnings = warnings;
        self
    }

    fn fatal(command: &str, code: ErrorCode, error: String) -> Envelope<serde_json::Value> {
        Envelope {
            schema_version: ENVELOPE_SCHEMA_VERSION,
            cli_version: CLI_VERSION,
            command: command.into(),
            operation_id: new_cli_op_id(),
            ok: false,
            partial: false,
            errors: vec![ErrorRecord::new(code, "fatal", "", error)],
            warnings: Vec::new(),
            data: serde_json::Value::Null,
        }
    }
}

fn exit_code_for_error(code: ErrorCode) -> i32 {
    match code {
        ErrorCode::Cancelled => EXIT_CANCELLED,
        ErrorCode::Conflict | ErrorCode::SourceChanged => EXIT_CONFLICT,
        ErrorCode::InvalidInput => EXIT_USAGE,
        _ => EXIT_ERROR,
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

fn review_apply(
    engine: &Engine,
    ids: &[String],
    plan: Option<&Path>,
    remove: bool,
    data_dir: &Path,
    json: bool,
) -> Result<()> {
    let (mut groups, warnings) = engine.review_groups_for_update(plan)?;
    let mut changed = 0usize;
    let mut target_paths = std::collections::HashSet::new();
    for id in ids {
        let Some(group) = groups.iter().find(|g| &g.id == id) else {
            return Err(sift_core::error::coded(
                ErrorCode::InvalidInput,
                format!("unknown review group {id}"),
            ));
        };
        for c in &group.copies {
            target_paths.insert(c.path.clone());
        }
        changed += 1;
    }
    let state = if remove {
        sift_core::review::DecisionState::Remove
    } else {
        sift_core::review::DecisionState::Keep
    };
    for group in &mut groups {
        for entry in &mut group.states {
            if target_paths.contains(&entry.path) {
                entry.state = state;
            }
        }
    }
    let decisions: Vec<sift_core::review::DecisionGroup> = groups
        .iter()
        .map(|g| sift_core::review::DecisionGroup {
            id: g.id.clone(),
            kind: g.kind.clone(),
            keeper: g.keeper.path.clone(),
            copies: g.copies.iter().map(|c| c.path.clone()).collect(),
            states: g.states.clone(),
        })
        .collect();
    engine.save_review_decisions(plan, &decisions)?;
    let data = serde_json::json!({
        "updated": changed,
        "decisions": data_dir.join("manifests").join("review.decisions.json").display().to_string(),
    });
    let env = Envelope::new("review update", data, Vec::new()).with_warnings(warnings.clone());
    if !json {
        for w in &warnings {
            eprintln!("warning: {w}");
        }
    }
    emit(json, &env, |v| {
        println!("updated {} group(s) -> {}", v["updated"], v["decisions"]);
    })?;
    Ok(())
}

fn default_out() -> Result<PathBuf> {
    if let Some(dirs) = UserDirs::new() {
        if let Some(pictures) = dirs.picture_dir() {
            return Ok(pictures.join("Sift"));
        }
        return Ok(dirs.home_dir().join("Pictures").join("Sift"));
    }
    if let Some(proj) = ProjectDirs::from("", "", "sift") {
        return Ok(proj.data_dir().join("Sift"));
    }
    Ok(Path::new("Sift").to_path_buf())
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

fn run_status(json: bool, data_dir: &Path, catalog_path: &Path, out: &Path) -> Result<()> {
    let data_lock = lock::DataDirLock::try_acquire(data_dir)?;
    let mut cat = Catalog::open(catalog_path)?;
    if data_lock.is_some() {
        match apply::reconcile(&mut cat, out) {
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
        apply::repair_journal_jsonl(&cat, data_dir)?;
    }
    let data = StatusData {
        catalog: cat.stats()?,
        progress: progress::read_state(data_dir),
    };
    let env = Envelope::new("status", data, Vec::new());
    emit(json, &env, |s| {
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
    })
}

fn run(cli: Cli) -> Result<i32> {
    let _ = cli.no_input;
    let mut exit_code = EXIT_OK;
    if let Some(jobs) = cli.jobs {
        if jobs == 0 {
            return Err(sift_core::error::coded(
                ErrorCode::InvalidInput,
                "--jobs must be > 0",
            ));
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
    let progress_mode: ProgressMode = cli.progress.into();
    let cancel = CancelToken::new();
    let signal_cancel = cancel.clone();
    let _ = ctrlc::set_handler(move || {
        eprintln!("cancelling...");
        signal_cancel.cancel();
    });
    if matches!(cli.command, Command::Status) {
        run_status(cli.json, &data_dir, &catalog_path, &out)?;
        return Ok(EXIT_OK);
    }
    let config = CoreConfig {
        data_dir: data_dir.clone(),
        cache_dir: cache_dir.clone(),
        out_dir: out.clone(),
        roots: Vec::new(),
        catalog: Some(catalog_path.clone()),
        model_dir: Some(model_base.clone()),
        jobs: cli.jobs,
    };
    let mut engine = Engine::open(config)?;
    let recovery = engine.recovery();
    if recovery.adopted + recovery.failed + recovery.tmp_removed > 0 {
        eprintln!(
            "reconcile: {} journal intents adopted, {} failed, {} temp files removed",
            recovery.adopted, recovery.failed, recovery.tmp_removed
        );
        for e in &recovery.errors {
            eprintln!("reconcile error: {e}");
        }
    }

    match cli.command {
        Command::Scan { roots } => {
            let progress =
                Progress::new_with_cancel("scan", &data_dir, progress_mode, cancel.clone());
            let outcome = engine.scan(&roots, &progress)?;
            progress.finish();
            if !outcome.errors.is_empty() {
                exit_code = EXIT_PARTIAL;
            }
            let env = Envelope::new("scan", outcome.report, outcome.errors);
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
        Command::Status => unreachable!("status handled before engine open"),
        Command::Dedup {
            command: DedupCommand::Plan { kinds },
        } => {
            let kinds: Vec<String> = if kinds.iter().any(|k| k == "all") {
                ["exact", "creation", "resized", "similar", "video"]
                    .into_iter()
                    .map(str::to_string)
                    .collect()
            } else {
                kinds
            };
            let progress =
                Progress::new_with_cancel("dedup plan", &data_dir, progress_mode, cancel.clone());
            let plan = engine.plan_dedup(&kinds, &progress)?;
            progress.finish();
            let manifest = data_dir.join("manifests").join("dedup.plan.json");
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
            command: DedupCommand::Apply { plan, apply },
        } => {
            let progress =
                Progress::new_with_cancel("dedup apply", &data_dir, progress_mode, cancel.clone());
            let report = engine.apply_dedup(plan.as_deref(), apply, &progress)?;
            progress.finish();
            let errors = report.errors.clone();
            if !errors.is_empty() {
                exit_code = EXIT_PARTIAL;
            }
            let env = Envelope::new("dedup apply", report, errors);
            emit(cli.json, &env, |r| {
                if r.applied {
                    println!(
                        "{} groups: {} moved ({} linked, {} copied cross-volume), {} skipped, {} conflicts, {} bytes",
                        r.groups, r.placed, r.hardlinked, r.copied, r.skipped, r.conflicts, r.bytes
                    );
                } else {
                    println!(
                        "{} groups: {} planned ({} linked, {} copied cross-volume), {} skipped, {} conflicts, {} bytes [dry-run; pass --apply]",
                        r.groups, r.copies, r.hardlinked, r.copied, r.skipped, r.conflicts, r.bytes
                    );
                }
            })?;
        }
        Command::Eval { set } => {
            let progress =
                Progress::new_with_cancel("eval", &data_dir, progress_mode, cancel.clone());
            let report = engine.eval(&set, &progress)?;
            progress.finish();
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
        Command::Review { command } => match command {
            ReviewCommand::List { plan } => {
                let (groups, warnings) = engine.review_groups_for_display(plan.as_deref())?;
                if !cli.json {
                    for w in &warnings {
                        eprintln!("warning: {w}");
                    }
                }
                let env = Envelope::new("review list", &groups, Vec::new()).with_warnings(warnings);
                emit(cli.json, &env, |groups| {
                    if groups.is_empty() {
                        println!("no duplicate groups");
                        return;
                    }
                    println!("groups: {}", groups.len());
                    for g in groups.iter() {
                        let verdict = if g
                            .states
                            .iter()
                            .any(|s| s.state == sift_core::review::DecisionState::Keep)
                        {
                            "keep"
                        } else if g
                            .states
                            .iter()
                            .any(|s| s.state == sift_core::review::DecisionState::Remove)
                        {
                            "remove"
                        } else {
                            "undecided"
                        };
                        println!(
                            "  {}  {}  [{}]  keeper {} (resolution {}, {} bytes)  copies {}",
                            g.id,
                            g.kind,
                            verdict,
                            g.keeper.path,
                            g.keeper_resolution.as_deref().unwrap_or("unknown"),
                            g.keeper.size,
                            g.copies.len()
                        );
                        for c in &g.copies {
                            let mark = g
                                .states
                                .iter()
                                .find(|s| s.path == c.path)
                                .map(|s| s.state.as_str())
                                .unwrap_or("undecided");
                            let resolution = c.resolution.as_deref().unwrap_or("unknown");
                            let distance = c
                                .match_distance
                                .as_ref()
                                .map(|d| match (d.dhash_bits, d.luma_mad) {
                                    (Some(bits), Some(mad)) => format!(
                                        "{}: {} dhash bits, luma MAD {:.3}",
                                        d.kind, bits, mad
                                    ),
                                    (Some(bits), None) => {
                                        format!("{}: {} dhash bits", d.kind, bits)
                                    }
                                    (None, Some(mad)) => {
                                        format!("{}: luma MAD {:.3}", d.kind, mad)
                                    }
                                    (None, None) => d.kind.clone(),
                                })
                                .unwrap_or_else(|| "unknown".into());
                            println!(
                                "    {}  {} (resolution {}, {} bytes, distance {})",
                                mark, c.path, resolution, c.size, distance
                            );
                        }
                    }
                })?;
            }
            ReviewCommand::Keep { groups: ids, plan } => {
                review_apply(&engine, &ids, plan.as_deref(), false, &data_dir, cli.json)?;
            }
            ReviewCommand::Remove { groups: ids, plan } => {
                review_apply(&engine, &ids, plan.as_deref(), true, &data_dir, cli.json)?;
            }
        },
        Command::Dates {
            granularity,
            layout,
            apply,
        } => {
            let progress =
                Progress::new_with_cancel("dates", &data_dir, progress_mode, cancel.clone());
            let report = engine.dates(granularity.into(), layout.into(), apply, &progress)?;
            progress.finish();
            let errors = report.errors.clone();
            if !errors.is_empty() {
                exit_code = EXIT_PARTIAL;
            }
            let env = Envelope::new("dates", report, errors);
            emit(cli.json, &env, |r| {
                println!(
                    "dates ({}/{}) {}: {} files, {} dated, {} undated, {} groups, {} moved ({} copied cross-volume, {} linked), {} skipped, {} dedup skipped, {} errors -> {}",
                    r.granularity,
                    r.layout,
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
            let report = engine.doctor(model.as_deref())?;
            let warnings = report.warnings.clone();
            let env = Envelope::new("doctor", report, Vec::new()).with_warnings(warnings);
            emit(cli.json, &env, |r| {
                println!(
                    "sift {} ({}/{}) semantic={}",
                    r.version, r.os, r.arch, r.semantic_feature
                );
                println!("  output: {}", r.out);
                println!("  data: {}", r.data_dir);
                println!("  catalog: {}", r.catalog);
                println!("  lock: {} (held: {})", r.lock_path, r.lock_held);
                match (r.disk_free_bytes, r.disk_total_bytes) {
                    (Some(free), Some(total)) => println!(
                        "  disk: {} MB free / {} MB total",
                        free / 1_048_576,
                        total / 1_048_576
                    ),
                    _ => println!("  disk: unknown"),
                }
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
                println!("  bundle: {} (redacted: {})", r.bundle, r.bundle_redacted);
            })?;
        }
        Command::Audit { format, file } => {
            let report = engine.audit(format.into(), file.as_deref())?;
            let env = Envelope::new("audit", report, Vec::new());
            emit(cli.json, &env, |r| {
                println!(
                    "audit: wrote {} ({} actions, {} manifests) format {}",
                    r.path, r.actions, r.manifests, r.format
                );
            })?;
        }
        Command::Run {
            roots,
            layout,
            apply,
        } => {
            let progress =
                Progress::new_with_cancel("run", &data_dir, progress_mode, cancel.clone());
            let report = engine.run(&roots, layout.into(), apply, &progress)?;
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
            let progress =
                Progress::new_with_cancel("clean", &data_dir, progress_mode, cancel.clone());
            let report = engine.clean(plan.as_deref(), apply, &progress)?;
            progress.finish();
            let errors = report.errors.clone();
            if !errors.is_empty() {
                exit_code = EXIT_PARTIAL;
            }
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
            let progress =
                Progress::new_with_cancel("models fetch", &data_dir, progress_mode, cancel.clone());
            let report = engine.models_fetch(model.as_deref(), &progress)?;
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
            let written = engine.taxonomy_init(&path, force)?;
            let bytes = std::fs::metadata(&written)?.len();
            let data = serde_json::json!({"path": written.to_string_lossy(), "bytes": bytes});
            let env = Envelope::new("taxonomy init", data, Vec::new());
            emit(cli.json, &env, |_| {
                println!("wrote starter taxonomy {}", written.display());
            })?;
        }
        #[cfg(feature = "semantic")]
        Command::Classify { taxonomy, model } => {
            let progress =
                Progress::new_with_cancel("classify", &data_dir, progress_mode, cancel.clone());
            let report = engine.classify(taxonomy, model.as_deref(), &progress)?;
            progress.finish();
            let errors = report.errors.clone();
            if !errors.is_empty() {
                exit_code = EXIT_PARTIAL;
            }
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
            let progress =
                Progress::new_with_cancel("organize", &data_dir, progress_mode, cancel.clone());
            let report = engine.organize(taxonomy, model.as_deref(), apply, &progress)?;
            progress.finish();
            let errors = report.errors.clone();
            if !errors.is_empty() {
                exit_code = EXIT_PARTIAL;
            }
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
        Command::Undo { op, dry_run } => {
            let progress =
                Progress::new_with_cancel("undo", &data_dir, progress_mode, cancel.clone());
            let report = engine.undo_with_options(op.as_deref(), dry_run, &progress)?;
            progress.finish();
            let errors = report.errors.clone();
            if !errors.is_empty() {
                exit_code = EXIT_PARTIAL;
            }
            let env = Envelope::new("undo", report, errors);
            emit(cli.json, &env, |r| {
                if r.applied {
                    println!(
                        "removed {} sift-created files, restored {} files, {} skipped, {} errors in {} ms",
                        r.removed,
                        r.restored,
                        r.skipped,
                        r.errors.len(),
                        r.elapsed_ms
                    );
                } else {
                    println!(
                        "dry-run: would remove {} sift-created files, would restore {} files, {} skipped, {} errors in {} ms [pass without --dry-run to apply]",
                        r.planned_remove,
                        r.planned_restore,
                        r.skipped,
                        r.errors.len(),
                        r.elapsed_ms
                    );
                }
            })?;
        }
        #[cfg(feature = "semantic")]
        Command::Cluster {
            model,
            threshold,
            k,
        } => {
            let progress =
                Progress::new_with_cancel("cluster", &data_dir, progress_mode, cancel.clone());
            let report = engine.cluster(model.as_deref(), threshold, k, &progress)?;
            progress.finish();
            let errors = report.errors.clone();
            if !errors.is_empty() {
                exit_code = EXIT_PARTIAL;
            }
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
            let progress =
                Progress::new_with_cancel("embed", &data_dir, progress_mode, cancel.clone());
            let report = engine.embed(model.as_deref(), limit, batch_size, &progress)?;
            progress.finish();
            let errors = report.errors.clone();
            if !errors.is_empty() {
                exit_code = EXIT_PARTIAL;
            }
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
    Ok(exit_code)
}

fn main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let raw_json = raw_args
        .iter()
        .take_while(|a| a.as_str() != "--")
        .any(|a| a == "--json");
    let cli = match Cli::try_parse_from(
        std::iter::once("sift".to_string()).chain(raw_args.iter().cloned()),
    ) {
        Ok(cli) => cli,
        Err(e) => {
            let code = e.exit_code();
            if raw_json && code != 0 {
                let env = Envelope::<serde_json::Value>::fatal(
                    "sift",
                    ErrorCode::InvalidInput,
                    e.render().to_string(),
                );
                if let Ok(text) = serde_json::to_string_pretty(&env) {
                    println!("{text}");
                }
                eprintln!("error: {e}");
                std::process::exit(EXIT_USAGE);
            }
            let _ = e.print();
            std::process::exit(code);
        }
    };
    let json = cli.json;
    let command = cli.command_name();
    match run(cli) {
        Ok(code) => {
            if code != EXIT_OK {
                std::process::exit(code);
            }
        }
        Err(e) => {
            let code = error_code(&e);
            if json {
                let env = Envelope::<serde_json::Value>::fatal(command, code, format!("{e:#}"));
                if let Ok(text) = serde_json::to_string_pretty(&env) {
                    println!("{text}");
                }
            }
            eprintln!("error: {e:#}");
            std::process::exit(exit_code_for_error(code));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_code_mapping_is_stable() {
        assert_eq!(exit_code_for_error(ErrorCode::Cancelled), 130);
        assert_eq!(exit_code_for_error(ErrorCode::Conflict), 4);
        assert_eq!(exit_code_for_error(ErrorCode::SourceChanged), 4);
        assert_eq!(exit_code_for_error(ErrorCode::InvalidInput), 2);
        assert_eq!(exit_code_for_error(ErrorCode::Internal), 1);
        assert_eq!(exit_code_for_error(ErrorCode::DiskFull), 1);
        assert_eq!(exit_code_for_error(ErrorCode::SourceMissing), 1);
        assert_eq!(exit_code_for_error(ErrorCode::CatalogBusy), 1);
    }

    #[test]
    fn envelope_fields_are_stable_and_partial_tracks_errors() {
        let env = Envelope::new("scan", serde_json::json!({"ok": true}), Vec::new());
        let v = serde_json::to_value(&env).unwrap();
        let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        for key in [
            "schema_version",
            "cli_version",
            "command",
            "operation_id",
            "ok",
            "partial",
            "errors",
            "warnings",
            "data",
        ] {
            assert!(
                keys.contains(&key),
                "missing envelope field {key}: {keys:?}"
            );
        }
        assert_eq!(v["schema_version"], 1);
        assert_eq!(v["ok"], true);
        assert_eq!(v["partial"], false);
        assert!(!v["operation_id"].as_str().unwrap().is_empty());

        let err = ErrorRecord::new(ErrorCode::SourceChanged, "hash", "/a.jpg", "changed");
        let env = Envelope::new("dedup apply", serde_json::json!({}), vec![err]);
        let v = serde_json::to_value(&env).unwrap();
        assert_eq!(v["ok"], false);
        assert_eq!(v["partial"], true);
        assert_eq!(v["errors"][0]["code"], "source_changed");
        assert_eq!(v["errors"][0]["retryable"], false);
        assert!(v["errors"][0]["hint"].as_str().unwrap().contains("rescan"));
    }
}
