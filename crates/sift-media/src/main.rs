use sift_media_core::{apply, audit, lock, progress, timeline};

use anyhow::Result;
use clap::Parser;
use directories::{ProjectDirs, UserDirs};
use serde::Serialize;
use std::path::{Path, PathBuf};

use sift_media_core::catalog::{Catalog, default_catalog_path};
use sift_media_core::error::{ErrorCode, ErrorRecord, error_code};
use sift_media_core::progress::{CancelToken, Progress, ProgressMode};
use sift_media_core::service::{CoreConfig, Engine, allowed_outputs};

const ENVELOPE_SCHEMA_VERSION: u32 = 1;
const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");
const EXIT_OK: i32 = 0;
const EXIT_ERROR: i32 = 1;
const EXIT_USAGE: i32 = 2;
const EXIT_PARTIAL: i32 = 3;
const EXIT_CONFLICT: i32 = 4;
const EXIT_CANCELLED: i32 = 130;

mod cli;
mod style;
use cli::*;

macro_rules! outln {
    ($($arg:tt)*) => {
        style::outln(format_args!($($arg)*))
    };
}

macro_rules! errln {
    ($($arg:tt)*) => {
        style::errln(format_args!($($arg)*))
    };
}

impl From<CliColor> for style::ColorMode {
    fn from(value: CliColor) -> Self {
        match value {
            CliColor::Auto => style::ColorMode::Auto,
            CliColor::Always => style::ColorMode::Always,
            CliColor::Never => style::ColorMode::Never,
        }
    }
}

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
            Command::Sort { .. } => "sort",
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
    catalog: sift_media_core::catalog::Stats,
    libraries: Vec<sift_media_core::catalog::RootRecord>,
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
        style::header(&env.command);
        human(&env.data);
        for e in &env.errors {
            style::error_record(e);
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
            return Err(sift_media_core::error::coded(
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
        sift_media_core::review::DecisionState::Remove
    } else {
        sift_media_core::review::DecisionState::Keep
    };
    for group in &mut groups {
        for entry in &mut group.states {
            if target_paths.contains(&entry.path) {
                entry.state = state;
            }
        }
    }
    let decisions: Vec<sift_media_core::review::DecisionGroup> = groups
        .iter()
        .map(|g| sift_media_core::review::DecisionGroup {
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
            style::warning(w);
        }
    }
    emit(json, &env, |v| {
        outln!(
            "{}: updated {} group(s) -> {}",
            style::paint(style::SUCCESS, "ok"),
            v["updated"],
            style::paint(style::DIM, &v["decisions"])
        );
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

fn legacy_data_dir() -> PathBuf {
    ProjectDirs::from("", "", "sift")
        .map(|p| p.data_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("sift-data"))
}

fn default_config_dir() -> PathBuf {
    let base = ProjectDirs::from("", "", "sift")
        .map(|p| p.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("sift-config"));
    #[cfg(target_os = "macos")]
    {
        base.join("config")
    }
    #[cfg(not(target_os = "macos"))]
    {
        base
    }
}

fn default_state_dir() -> PathBuf {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(xdg).join("sift");
        }
        if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(home)
                .join(".local")
                .join("state")
                .join("sift");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(proj) = ProjectDirs::from("", "", "sift") {
            return proj.data_dir().join("state");
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(proj) = ProjectDirs::from("", "", "sift") {
            if let Some(base) = proj.data_local_dir().parent() {
                return base.join("state");
            }
            return proj.data_local_dir().join("state");
        }
    }
    legacy_data_dir()
}

fn default_cache_dir() -> PathBuf {
    ProjectDirs::from("", "", "sift")
        .map(|p| p.cache_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("sift-cache"))
}

fn resolve_state_dir(cli: &Cli) -> Result<PathBuf> {
    match (&cli.state_dir, &cli.data_dir) {
        (Some(state), Some(data)) => {
            if state != data {
                return Err(sift_media_core::error::coded(
                    ErrorCode::InvalidInput,
                    "--state-dir and --data-dir name different directories; use --state-dir",
                ));
            }
            Ok(state.clone())
        }
        (Some(state), None) => Ok(state.clone()),
        (None, Some(data)) => Ok(data.clone()),
        (None, None) => {
            let state = default_state_dir();
            let legacy = legacy_data_dir();
            if !state.join("catalog.sqlite").exists() && legacy.join("catalog.sqlite").exists() {
                Ok(legacy)
            } else {
                Ok(state)
            }
        }
    }
}

#[cfg(feature = "semantic")]
fn resolve_taxonomy_path(
    explicit: Option<PathBuf>,
    config_dir: &Path,
    out: &Path,
) -> Result<(PathBuf, Option<String>)> {
    if let Some(path) = explicit {
        return Ok((path, None));
    }
    let configured = config_dir.join("taxonomy.toml");
    if configured.is_file() {
        return Ok((configured, None));
    }
    let legacy = out.join("taxonomy.toml");
    if legacy.is_file() {
        return Ok((
            legacy.clone(),
            Some(format!(
                "reading legacy taxonomy {}; move it to {} or run `sift taxonomy init`",
                legacy.display(),
                configured.display()
            )),
        ));
    }
    Err(sift_media_core::error::coded(
        ErrorCode::InvalidInput,
        format!(
            "no taxonomy found at {}; run `sift taxonomy init` first",
            configured.display()
        ),
    ))
}

fn run_status(
    json: bool,
    data_dir: &Path,
    catalog_path: &Path,
    out: &Path,
    out_explicit: bool,
) -> Result<()> {
    let data_lock = lock::DataDirLock::try_acquire(data_dir)?;
    let mut cat = Catalog::open(catalog_path)?;
    if data_lock.is_some() {
        let outs = allowed_outputs(
            &cat,
            out_explicit.then_some(out),
            (!out_explicit).then_some(out),
        )?;
        match apply::reconcile_with_outs(&mut cat, &outs) {
            Ok(r) if r.adopted + r.failed + r.tmp_removed > 0 => {
                errln!(
                    "{}: {} journal intents adopted, {} failed, {} temp files removed",
                    style::paint(style::ACCENT, "reconcile"),
                    r.adopted,
                    r.failed,
                    r.tmp_removed
                );
                for e in &r.errors {
                    style::fatal(e, None);
                }
            }
            Ok(_) => {}
            Err(e) => style::warning(format!("reconcile failed: {e:#}")),
        }
        apply::repair_journal_jsonl(&cat, data_dir)?;
    }
    let libraries = cat.root_records()?;
    let data = StatusData {
        catalog: cat.stats()?,
        libraries,
        progress: progress::read_state(data_dir),
    };
    let env = Envelope::new("status", data, Vec::new());
    emit(json, &env, |s| {
        outln!(
            "{}: {} files ({} images, {} videos), {} unique hashes, {} media hashes, {} roots",
            style::label("catalog"),
            s.catalog.files,
            s.catalog.images,
            s.catalog.videos,
            s.catalog.unique_hashes,
            s.catalog.media_hashes,
            s.catalog.roots
        );
        for lib in &s.libraries {
            let managed = lib
                .managed_dir
                .as_deref()
                .map(|m| format!(" managed: {m}"))
                .unwrap_or_default();
            outln!(
                "  {}: {} ({}){}",
                style::label("library"),
                style::paint(style::DIM, &lib.path),
                lib.id,
                managed
            );
        }
        for m in &s.catalog.models {
            outln!(
                "  {} {}: {} done, {} frames, {} pending",
                style::label("embeddings"),
                m.model_id,
                m.embeddings,
                m.frames,
                m.pending
            );
        }
        for c in &s.catalog.classifications {
            outln!(
                "  {} {} model {}: {} done, {} unknown",
                style::label("classify"),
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
            outln!(
                "  {}: {} {} {}/{} {} {}% rate {} eta {} rss {}",
                style::label("active job"),
                p.get("command").and_then(|v| v.as_str()).unwrap_or("?"),
                p.get("phase").and_then(|v| v.as_str()).unwrap_or("?"),
                done,
                total,
                p.get("unit").and_then(|v| v.as_str()).unwrap_or(""),
                style::paint(style::ACCENT, format!("{pct}%")),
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
            return Err(sift_media_core::error::coded(
                ErrorCode::InvalidInput,
                "--jobs must be > 0",
            ));
        }
        rayon::ThreadPoolBuilder::new()
            .num_threads(jobs)
            .build_global()?;
    }
    let out_explicit = cli.out.is_some();
    let out = cli.out.clone().map(Ok).unwrap_or_else(default_out)?;
    let state_dir = resolve_state_dir(&cli)?;
    let data_dir = state_dir.clone();
    let config_dir = cli.config_dir.clone().unwrap_or_else(default_config_dir);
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
        errln!("{}: cancelling...", style::paint(style::WARN, "warning"));
        signal_cancel.cancel();
    });
    if matches!(cli.command, Command::Status) {
        run_status(cli.json, &data_dir, &catalog_path, &out, out_explicit)?;
        return Ok(EXIT_OK);
    }
    let config = CoreConfig {
        data_dir: data_dir.clone(),
        cache_dir: cache_dir.clone(),
        config_dir: Some(config_dir.clone()),
        out_dir: out.clone(),
        out_explicit,
        root: cli.root.clone(),
        roots: Vec::new(),
        catalog: Some(catalog_path.clone()),
        model_dir: Some(model_base.clone()),
        jobs: cli.jobs,
    };
    let mut engine = Engine::open(config)?;
    let recovery = engine.recovery();
    if recovery.adopted + recovery.failed + recovery.tmp_removed > 0 {
        errln!(
            "{}: {} journal intents adopted, {} failed, {} temp files removed",
            style::paint(style::ACCENT, "reconcile"),
            recovery.adopted,
            recovery.failed,
            recovery.tmp_removed
        );
        for e in &recovery.errors {
            style::fatal(e, None);
        }
    }

    let command_name = cli.command_name();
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
                outln!(
                    "{}: scanned {} media files ({} images, {} videos): {} hashed, {} reused, {} hardlinked, {} unsupported skipped",
                    style::paint(style::SUCCESS, "ok"),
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
                outln!(
                    "{}: {} duplicate groups, {} removable copies, {} bytes reclaimable, {} errors -> {}",
                    style::paint(style::SUCCESS, "ok"),
                    p.groups.len(),
                    p.copies,
                    p.bytes_reclaimable,
                    p.errors.len(),
                    style::paint(style::DIM, manifest.display())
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
                    outln!(
                        "{}: {} groups: {} moved ({} linked, {} copied cross-volume), {} skipped, {} conflicts, {} bytes",
                        style::paint(style::SUCCESS, "ok"),
                        r.groups,
                        r.placed,
                        r.hardlinked,
                        r.copied,
                        r.skipped,
                        r.conflicts,
                        r.bytes
                    );
                } else {
                    outln!(
                        "{}: {} groups: {} planned ({} linked, {} copied cross-volume), {} skipped, {} conflicts, {} bytes",
                        style::paint(style::WARN, "dry-run"),
                        r.groups,
                        r.copies,
                        r.hardlinked,
                        r.copied,
                        r.skipped,
                        r.conflicts,
                        r.bytes
                    );
                    outln!(
                        "  {}: pass {} to stage copies",
                        style::paint(style::ACCENT, "next"),
                        style::paint(style::BOLD, "--apply")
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
                outln!(
                    "{}: eval {}: {} files, {} truth items, {} positive pairs, {} negative pairs, {} unlabeled, {} plan errors",
                    style::paint(style::SUCCESS, "ok"),
                    style::paint(style::DIM, &r.set),
                    r.files,
                    r.truth_items,
                    r.positive_pairs,
                    r.negative_pairs,
                    r.unlabeled_files,
                    r.plan_errors
                );
                for t in &r.truth {
                    outln!(
                        "  {} {:>9}: {:>5} pairs, {:>5} missed ({:.2}%)",
                        style::label("truth"),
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
                    outln!(
                        "  {} {:>9}: {:>5} groups, {:>5} pairs, {:>5} TP, {:>5} FP, precision {}, fp rate {:.5}%",
                        style::label("pred"),
                        p.kind,
                        p.groups,
                        p.predicted_pairs,
                        p.true_positive_pairs,
                        p.false_positive_pairs,
                        prec,
                        p.false_positive_rate * 100.0
                    );
                }
                outln!(
                    "  {}: detected {}/{} (miss {:.2}%), predicted pairs {} (TP {}, FP {}), precision {}, fp rate {:.5}%",
                    style::label("overall"),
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
        Command::Review { command } => {
            match command {
                ReviewCommand::List { plan } => {
                    let (groups, warnings) = engine.review_groups_for_display(plan.as_deref())?;
                    if !cli.json {
                        for w in &warnings {
                            style::warning(w);
                        }
                    }
                    let env =
                        Envelope::new("review list", &groups, Vec::new()).with_warnings(warnings);
                    emit(cli.json, &env, |groups| {
                        if groups.is_empty() {
                            outln!(
                                "{}: no duplicate groups",
                                style::paint(style::SUCCESS, "ok")
                            );
                            return;
                        }
                        outln!("{}: {}", style::label("groups"), groups.len());
                        for g in groups.iter() {
                            let verdict =
                                if g.states.iter().any(|s| {
                                    s.state == sift_media_core::review::DecisionState::Keep
                                }) {
                                    "keep"
                                } else if g.states.iter().any(|s| {
                                    s.state == sift_media_core::review::DecisionState::Remove
                                }) {
                                    "remove"
                                } else {
                                    "undecided"
                                };
                            let verdict_style = match verdict {
                                "keep" => style::SUCCESS,
                                "remove" => style::ERROR,
                                _ => style::WARN,
                            };
                            outln!(
                                "  {}  {}  {}  keeper {} (resolution {}, {} bytes)  copies {}",
                                style::paint(style::ACCENT, &g.id),
                                style::paint(style::BOLD, &g.kind),
                                style::paint(verdict_style, format!("[{verdict}]")),
                                style::paint(style::DIM, &g.keeper.path),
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
                                let mark_style = match mark {
                                    "keep" => style::SUCCESS,
                                    "remove" => style::ERROR,
                                    _ => style::WARN,
                                };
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
                                outln!(
                                    "    {}  {} (resolution {}, {} bytes, distance {})",
                                    style::paint(mark_style, mark),
                                    style::paint(style::DIM, &c.path),
                                    resolution,
                                    c.size,
                                    distance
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
            }
        }
        Command::Dates {
            granularity,
            layout,
            plan,
            apply,
        } => {
            let progress =
                Progress::new_with_cancel("dates", &data_dir, progress_mode, cancel.clone());
            let report = engine.dates_with_plan(
                granularity.into(),
                layout.into(),
                apply,
                plan.as_deref(),
                &progress,
            )?;
            progress.finish();
            let errors = report.errors.clone();
            if !errors.is_empty() {
                exit_code = EXIT_PARTIAL;
            }
            let env = Envelope::new("dates", report, errors);
            emit(cli.json, &env, |r| {
                let status = if r.applied {
                    style::paint(style::SUCCESS, "ok")
                } else {
                    style::paint(style::WARN, "dry-run")
                };
                outln!(
                    "{status}: dates ({}/{}) {} files, {} dated, {} undated, {} groups, {} moved ({} copied cross-volume, {} linked), {} rebucketed, {} already sorted, {} skipped, {} dedup skipped, {} errors -> {}",
                    style::paint(style::BOLD, &r.granularity),
                    style::paint(style::BOLD, &r.layout),
                    r.total_files,
                    r.dated,
                    r.undated,
                    r.groups.len(),
                    r.placed,
                    r.copied,
                    r.hardlinked,
                    r.rebucketed,
                    r.already_sorted,
                    r.skipped,
                    r.skipped_dedup,
                    r.errors.len(),
                    style::paint(style::DIM, &r.manifest)
                );
                if !r.applied {
                    let shown = r.groups.len().min(10);
                    for g in r.groups.iter().take(shown) {
                        let sample = g
                            .items
                            .iter()
                            .find(|i| i.action == "planned")
                            .or_else(|| g.items.first())
                            .map(|i| i.dst.as_str())
                            .unwrap_or("");
                        outln!(
                            "  {}: {} files, e.g. {}",
                            style::paint(style::BOLD, &g.label),
                            g.count,
                            style::paint(style::DIM, sample)
                        );
                    }
                    if r.groups.len() > shown {
                        outln!(
                            "  ... {} more groups in {}",
                            r.groups.len() - shown,
                            r.manifest
                        );
                    }
                    outln!(
                        "  {}: plan {}; rerun with {} to move files into {}",
                        style::paint(style::ACCENT, "next"),
                        style::paint(style::DIM, &r.plan_manifest),
                        style::paint(style::BOLD, "--apply"),
                        style::paint(style::DIM, &r.out)
                    );
                }
            })?;
        }
        Command::Doctor { model } => {
            let mut report = engine.doctor(model.as_deref())?;
            let default_state = default_state_dir();
            if data_dir == legacy_data_dir() && default_state != data_dir {
                report.warnings.push(format!(
                    "using legacy state directory {}; new default is {}; move state when no sift process is running",
                    data_dir.display(),
                    default_state.display()
                ));
            }
            let warnings = report.warnings.clone();
            let env = Envelope::new("doctor", report, Vec::new()).with_warnings(warnings);
            emit(cli.json, &env, |r| {
                outln!(
                    "{}: {} ({}/{}) {}",
                    style::label("version"),
                    r.version,
                    r.os,
                    r.arch,
                    style::paint(
                        if r.semantic_feature {
                            style::SUCCESS
                        } else {
                            style::WARN
                        },
                        format!("semantic={}", r.semantic_feature)
                    )
                );
                outln!(
                    "  {}: {} ({})",
                    style::label("output"),
                    style::paint(style::DIM, &r.out),
                    r.out_mode
                );
                outln!(
                    "  {}: {}",
                    style::label("state"),
                    style::paint(style::DIM, &r.state_dir)
                );
                outln!(
                    "  {}: {}",
                    style::label("config"),
                    style::paint(style::DIM, &r.config_dir)
                );
                outln!(
                    "  {}: {}",
                    style::label("catalog"),
                    style::paint(style::DIM, &r.catalog)
                );
                outln!(
                    "  {}: {} (held: {})",
                    style::label("lock"),
                    style::paint(style::DIM, &r.lock_path),
                    style::paint(
                        if r.lock_held {
                            style::SUCCESS
                        } else {
                            style::WARN
                        },
                        r.lock_held
                    )
                );
                match (r.disk_free_bytes, r.disk_total_bytes) {
                    (Some(free), Some(total)) => outln!(
                        "  {}: {} MB free / {} MB total",
                        style::label("disk"),
                        free / 1_048_576,
                        total / 1_048_576
                    ),
                    _ => outln!(
                        "  {}: {}",
                        style::label("disk"),
                        style::paint(style::WARN, "unknown")
                    ),
                }
                for t in &r.tools {
                    let status = if t.available {
                        style::paint(style::SUCCESS, "ok")
                    } else {
                        style::paint(style::ERROR, "missing")
                    };
                    let version = if t.version.is_empty() {
                        String::new()
                    } else {
                        format!(" — {}", t.version)
                    };
                    outln!("  {}: {status}{version}", style::label(&t.name));
                }
                outln!(
                    "  {}: {}: {}",
                    style::label("model"),
                    r.model,
                    style::paint(
                        if r.model_installed {
                            style::SUCCESS
                        } else {
                            style::WARN
                        },
                        if r.model_installed {
                            "installed"
                        } else {
                            "not downloaded"
                        }
                    )
                );
                for root in &r.roots {
                    let status = if root.available {
                        style::paint(style::SUCCESS, "ok")
                    } else {
                        style::paint(style::ERROR, "OFFLINE")
                    };
                    let managed = root
                        .managed_dir
                        .as_deref()
                        .map(|m| format!(", managed: {m}"))
                        .unwrap_or_default();
                    outln!(
                        "  {}: {status}: {} ({}{})",
                        style::label("root"),
                        style::paint(style::DIM, &root.path),
                        root.id,
                        managed
                    );
                }
                outln!(
                    "  {}: {} files ({} images, {} videos), {} manifest(s)",
                    style::label("catalog"),
                    r.stats.files,
                    r.stats.images,
                    r.stats.videos,
                    r.manifests.len()
                );
                for w in &r.warnings {
                    outln!("  {}: {}", style::paint(style::WARN, "warning"), w);
                }
                outln!(
                    "  {}: {} (redacted: {})",
                    style::label("bundle"),
                    style::paint(style::DIM, &r.bundle),
                    r.bundle_redacted
                );
            })?;
        }
        Command::Audit { format, file } => {
            let report = engine.audit(format.into(), file.as_deref())?;
            let env = Envelope::new("audit", report, Vec::new());
            emit(cli.json, &env, |r| {
                outln!(
                    "{}: wrote {} ({} actions, {} manifests) format {}",
                    style::paint(style::SUCCESS, "ok"),
                    style::paint(style::DIM, &r.path),
                    r.actions,
                    r.manifests,
                    r.format
                );
            })?;
        }
        Command::Run {
            roots,
            granularity,
            layout,
            apply,
        }
        | Command::Sort {
            roots,
            granularity,
            layout,
            apply,
        } => {
            let command = command_name;
            let progress =
                Progress::new_with_cancel(command, &data_dir, progress_mode, cancel.clone());
            let report = engine.run_with_granularity(
                &roots,
                granularity.into(),
                layout.into(),
                apply,
                &progress,
            )?;
            progress.finish();
            let env = Envelope::new(command, report, Vec::new());
            emit(cli.json, &env, |r| {
                let status = if r.applied {
                    style::paint(style::SUCCESS, "ok")
                } else {
                    style::paint(style::WARN, "dry-run")
                };
                outln!(
                    "{status}: {} ({}/{}): {} files scanned ({} images, {} videos), {} duplicate groups / {} copies ({} bytes reclaimable), dates {} files ({} dated, {} undated, {} groups), {} moved ({} copied cross-volume, {} linked), {} rebucketed, {} already sorted, {} skipped, {} dedup skipped -> {}",
                    command,
                    style::paint(style::BOLD, &r.granularity),
                    style::paint(style::BOLD, &r.layout),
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
                    r.rebucketed,
                    r.already_sorted,
                    r.skipped,
                    r.skipped_dedup,
                    style::paint(style::DIM, &r.out)
                );
                if !r.applied {
                    outln!(
                        "  {}: rerun with {} to apply {} (plan {})",
                        style::paint(style::ACCENT, "next"),
                        style::paint(style::BOLD, "--apply"),
                        command,
                        style::paint(style::DIM, &r.plan_manifest)
                    );
                }
                outln!(
                    "  {}: {}",
                    style::label("manifest"),
                    style::paint(style::DIM, &r.dates_manifest)
                );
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
                let status = if r.applied {
                    style::paint(style::SUCCESS, "ok")
                } else {
                    style::paint(style::WARN, "dry-run")
                };
                outln!(
                    "{status}: {} groups: {} planned, {} moved to trash, {} skipped, {} bytes planned, {} bytes moved, {} errors",
                    r.groups,
                    r.planned,
                    r.moved,
                    r.skipped,
                    r.bytes_planned,
                    r.bytes_moved,
                    r.errors.len()
                );
                if !r.applied {
                    outln!(
                        "  {}: rerun with {} to move verified duplicates to OS trash",
                        style::paint(style::ACCENT, "next"),
                        style::paint(style::BOLD, "--apply")
                    );
                }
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
                outln!(
                    "{}: {}: {} files in {} ({} fetched, {} existing, {} bytes)",
                    style::paint(style::SUCCESS, "ok"),
                    r.model,
                    r.files,
                    style::paint(style::DIM, &r.dir),
                    r.fetched,
                    r.existing,
                    r.bytes
                );
            })?;
        }
        #[cfg(feature = "semantic")]
        Command::Taxonomy {
            command: TaxonomyCommand::Init { file, force },
        } => {
            let path = file.unwrap_or_else(|| config_dir.join("taxonomy.toml"));
            let written = engine.taxonomy_init(&path, force)?;
            let bytes = std::fs::metadata(&written)?.len();
            let data = serde_json::json!({"path": written.to_string_lossy(), "bytes": bytes});
            let env = Envelope::new("taxonomy init", data, Vec::new());
            emit(cli.json, &env, |_| {
                outln!(
                    "{}: wrote starter taxonomy {}",
                    style::paint(style::SUCCESS, "ok"),
                    style::paint(style::DIM, written.display())
                );
            })?;
        }
        #[cfg(feature = "semantic")]
        Command::Classify { taxonomy, model } => {
            let (taxonomy, legacy_warning) = resolve_taxonomy_path(taxonomy, &config_dir, &out)?;
            let warnings: Vec<String> = legacy_warning.into_iter().collect();
            if !cli.json {
                for w in &warnings {
                    style::warning(w);
                }
            }
            let progress =
                Progress::new_with_cancel("classify", &data_dir, progress_mode, cancel.clone());
            let report = engine.classify(taxonomy, model.as_deref(), &progress)?;
            progress.finish();
            let errors = report.errors.clone();
            if !errors.is_empty() {
                exit_code = EXIT_PARTIAL;
            }
            let env = Envelope::new("classify", report, errors).with_warnings(warnings);
            emit(cli.json, &env, |r| {
                let accepted: usize = r
                    .counts
                    .iter()
                    .filter(|(k, _)| k.as_str() != "unknown")
                    .map(|(_, v)| *v)
                    .sum();
                outln!(
                    "{}: {}: {} classified ({} pending, {} already), {} accepted, {} unknown, {} ms",
                    style::paint(style::SUCCESS, "ok"),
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
            let (taxonomy, legacy_warning) = resolve_taxonomy_path(taxonomy, &config_dir, &out)?;
            let warnings: Vec<String> = legacy_warning.into_iter().collect();
            if !cli.json {
                for w in &warnings {
                    style::warning(w);
                }
            }
            let progress =
                Progress::new_with_cancel("organize", &data_dir, progress_mode, cancel.clone());
            let report = engine.organize(taxonomy, model.as_deref(), apply, &progress)?;
            progress.finish();
            let errors = report.errors.clone();
            if !errors.is_empty() {
                exit_code = EXIT_PARTIAL;
            }
            let env = Envelope::new("organize", report, errors).with_warnings(warnings);
            emit(cli.json, &env, |r| {
                let status = if r.applied {
                    style::paint(style::SUCCESS, "ok")
                } else {
                    style::paint(style::WARN, "dry-run")
                };
                outln!(
                    "{status}: {}: {} classified hashes ({} unknown), {} files planned, {} placed ({} copied, {} hardlinked), {} skipped, {} dedup copies skipped, {} errors",
                    r.model,
                    r.classified_hashes,
                    r.unknown_hashes,
                    r.planned_files,
                    r.placed,
                    r.copied,
                    r.hardlinked,
                    r.skipped,
                    r.skipped_dedup,
                    r.errors.len()
                );
                if !r.applied {
                    outln!(
                        "  {}: rerun with {} to create files and journal entries",
                        style::paint(style::ACCENT, "next"),
                        style::paint(style::BOLD, "--apply")
                    );
                }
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
                    outln!(
                        "{}: removed {} sift-created files, restored {} files, {} skipped, {} errors in {} ms",
                        style::paint(style::SUCCESS, "ok"),
                        r.removed,
                        r.restored,
                        r.skipped,
                        r.errors.len(),
                        r.elapsed_ms
                    );
                } else {
                    outln!(
                        "{}: would remove {} sift-created files, would restore {} files, {} skipped, {} errors in {} ms",
                        style::paint(style::WARN, "dry-run"),
                        r.planned_remove,
                        r.planned_restore,
                        r.skipped,
                        r.errors.len(),
                        r.elapsed_ms
                    );
                    outln!(
                        "  {}: rerun without {} to apply",
                        style::paint(style::ACCENT, "next"),
                        style::paint(style::BOLD, "--dry-run")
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
                outln!(
                    "{}: {}: {} vectors, {} clusters ({} clustered, {} singletons), {} copied, {} hardlinked, {} skipped in {} ms",
                    style::paint(style::SUCCESS, "ok"),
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
                outln!(
                    "{}: {} embedded ({} images, {} videos / {} frames) in {} ms ({} attempted, {} pending of {}, {} failed, {} skipped missing)",
                    style::label(&r.model),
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
            style::init(style::mode_from_args(&raw_args), raw_json);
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
                style::fatal(e, None);
                std::process::exit(EXIT_USAGE);
            }
            let _ = e.print();
            std::process::exit(code);
        }
    };
    style::init(cli.color.into(), cli.json);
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
            style::fatal(format!("{e:#}"), Some(code.hint()));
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
