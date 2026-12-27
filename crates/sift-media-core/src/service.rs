//! Stable service layer for desktop, GUI, and future FFI consumers.
//! Owns the data-dir lock and SQLite catalog for one engine session.

use anyhow::{Context, Result};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

use crate::apply::{self, ApplyReport, ReconcileReport};
use crate::audit::{self, AuditFormat, AuditReport};
use crate::catalog::{Catalog, HistoryEntry, Stats};
use crate::clean::{self, CleanOptions, CleanReport};
use crate::dedup::{self, Plan};
use crate::doctor::{self, DoctorReport};
use crate::error::{ErrorCode, coded};
use crate::eval::{self, EvalReport};
use crate::fsutil;
use crate::lock::DataDirLock;
use crate::models;
use crate::progress::Progress;
use crate::run::{self, RunOptions, RunReport};
use crate::scan::{self, ScanError, ScanReport};
use crate::taxonomy;
use crate::timeline::{self, Granularity, Layout, TimelineReport};
use crate::undo::{self, UndoReport};

#[derive(Debug, Clone)]
pub struct CoreConfig {
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub out_dir: PathBuf,
    pub roots: Vec<PathBuf>,
    pub catalog: Option<PathBuf>,
    pub model_dir: Option<PathBuf>,
    pub jobs: Option<usize>,
}

impl CoreConfig {
    pub fn new(
        data_dir: impl Into<PathBuf>,
        cache_dir: impl Into<PathBuf>,
        out_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            data_dir: data_dir.into(),
            cache_dir: cache_dir.into(),
            out_dir: out_dir.into(),
            roots: Vec::new(),
            catalog: None,
            model_dir: None,
            jobs: None,
        }
    }

    pub fn catalog_path(&self) -> PathBuf {
        self.catalog
            .clone()
            .unwrap_or_else(|| self.data_dir.join("catalog.sqlite"))
    }

    pub fn model_dir(&self) -> PathBuf {
        self.model_dir
            .clone()
            .unwrap_or_else(|| self.cache_dir.join("models"))
    }

    pub fn frames_dir(&self) -> PathBuf {
        self.cache_dir.join("frames")
    }

    fn manifest(&self, name: &str) -> PathBuf {
        self.data_dir.join("manifests").join(name)
    }

    fn plan_path(&self, plan: Option<&Path>) -> PathBuf {
        plan.map(Path::to_path_buf)
            .unwrap_or_else(|| self.manifest("dedup.plan.json"))
    }
}

#[derive(Debug, Serialize)]
pub struct ScanOutcome {
    pub report: ScanReport,
    pub errors: Vec<ScanError>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Overview {
    pub files: i64,
    pub images: i64,
    pub videos: i64,
    pub unique_hashes: i64,
    pub media_hashes: i64,
    pub roots: Vec<(String, String)>,
    pub dedup_groups: usize,
    pub dedup_copies: usize,
    pub dedup_review_groups: usize,
    pub dedup_bytes_reclaimable: i64,
    pub dates_files: usize,
    pub dates_dated: usize,
    pub dates_undated: usize,
    pub history_entries: usize,
}

pub struct Engine {
    config: CoreConfig,
    catalog: Catalog,
    _lock: DataDirLock,
    recovery: ReconcileReport,
}

impl Engine {
    pub fn open(mut config: CoreConfig) -> Result<Self> {
        config.out_dir = fsutil::resolve_existing(&config.out_dir);
        let lock = DataDirLock::acquire(&config.data_dir)?;
        let mut catalog = Catalog::open(&config.catalog_path())?;
        let recovery = apply::reconcile(&mut catalog, &config.out_dir)?;
        apply::repair_journal_jsonl(&catalog, &config.data_dir)?;
        Ok(Self {
            config,
            catalog,
            _lock: lock,
            recovery,
        })
    }

    pub fn config(&self) -> &CoreConfig {
        &self.config
    }

    pub fn set_out_dir(&mut self, out_dir: PathBuf) {
        self.config.out_dir = fsutil::resolve_existing(&out_dir);
    }

    pub fn recovery(&self) -> &ReconcileReport {
        &self.recovery
    }

    pub fn history(&self) -> Result<Vec<HistoryEntry>> {
        self.catalog.journal_history()
    }

    pub fn stats(&self) -> Result<Stats> {
        self.catalog.stats()
    }

    pub fn roots(&self) -> Result<Vec<(String, String)>> {
        self.catalog.roots()
    }

    fn manifest_value(&self, name: &str) -> Option<serde_json::Value> {
        let text = fs::read_to_string(self.config.manifest(name)).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn overview(&self) -> Result<Overview> {
        let stats = self.catalog.stats()?;
        let roots = self.catalog.roots()?;
        let mut overview = Overview {
            files: stats.files,
            images: stats.images,
            videos: stats.videos,
            unique_hashes: stats.unique_hashes,
            media_hashes: stats.media_hashes,
            roots,
            ..Default::default()
        };
        if let Some(plan) = self.manifest_value("dedup.plan.json") {
            if let Some(groups) = plan.get("groups").and_then(|v| v.as_array()) {
                overview.dedup_groups = groups.len();
                overview.dedup_review_groups = groups
                    .iter()
                    .filter(|g| g.get("review_only").and_then(|v| v.as_bool()) == Some(true))
                    .count();
            }
            overview.dedup_copies =
                plan.get("copies").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            overview.dedup_bytes_reclaimable = plan
                .get("bytes_reclaimable")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
        }
        if let Some(dates) = self.manifest_value("dates.json") {
            overview.dates_files = dates
                .get("total_files")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            overview.dates_dated =
                dates.get("dated").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            overview.dates_undated =
                dates.get("undated").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        }
        overview.history_entries = self.catalog.journal_history()?.len();
        Ok(overview)
    }

    pub fn scan(&mut self, roots: &[PathBuf], progress: &Progress) -> Result<ScanOutcome> {
        progress.check_cancel()?;
        let roots = if roots.is_empty() {
            &self.config.roots
        } else {
            roots
        };
        if roots.is_empty() {
            return Err(coded(
                ErrorCode::InvalidInput,
                "scan needs at least one scan root",
            ));
        }
        fsutil::ensure_out_not_covering_roots(&self.config.out_dir, roots)?;
        let (report, errors) = scan::scan_with_out(
            &mut self.catalog,
            roots,
            &self.config.out_dir,
            self.config.jobs,
            progress,
        )?;
        fsutil::atomic_write(
            &self.config.manifest("scan.json"),
            format!(
                "{}\n",
                serde_json::to_string_pretty(&serde_json::json!({
                    "report": &report,
                    "errors": &errors
                }))?
            )
            .as_bytes(),
        )?;
        Ok(ScanOutcome { report, errors })
    }

    pub fn plan_dedup(&mut self, kinds: &[String], progress: &Progress) -> Result<Plan> {
        progress.check_cancel()?;
        let plan = dedup::plan_excluding_out(
            &mut self.catalog,
            kinds,
            &self.config.frames_dir(),
            &self.config.out_dir,
            progress,
        )?;
        fsutil::atomic_write(
            &self.config.manifest("dedup.plan.json"),
            format!("{}\n", serde_json::to_string_pretty(&plan)?).as_bytes(),
        )?;
        Ok(plan)
    }

    pub fn apply_dedup(
        &mut self,
        plan: Option<&Path>,
        apply: bool,
        progress: &Progress,
    ) -> Result<ApplyReport> {
        progress.check_cancel()?;
        let roots: Vec<PathBuf> = self
            .catalog
            .roots()?
            .into_iter()
            .map(|(_, path)| PathBuf::from(path))
            .collect();
        if !roots.is_empty() {
            fsutil::ensure_out_not_covering_roots(&self.config.out_dir, &roots)?;
        }
        let plan_path = self.config.plan_path(plan);
        let text = fs::read_to_string(&plan_path)
            .with_context(|| format!("read plan {}", plan_path.display()))?;
        let parsed: Plan = serde_json::from_str(&text)
            .with_context(|| format!("parse plan {}", plan_path.display()))?;
        if apply {
            apply::apply(
                &mut self.catalog,
                &parsed,
                &self.config.out_dir,
                &self.config.data_dir,
                progress,
            )
        } else {
            apply::preview(
                &mut self.catalog,
                &parsed,
                &self.config.out_dir,
                &self.config.data_dir,
                progress,
            )
        }
    }

    pub fn dates(
        &mut self,
        granularity: Granularity,
        layout: Layout,
        apply: bool,
        progress: &Progress,
    ) -> Result<TimelineReport> {
        progress.check_cancel()?;
        timeline::build(
            &mut self.catalog,
            &self.config.out_dir,
            &self.config.data_dir,
            granularity,
            layout,
            apply,
            progress,
        )
    }

    pub fn plan_dates(
        &mut self,
        granularity: Granularity,
        layout: Layout,
        progress: &Progress,
    ) -> Result<TimelineReport> {
        self.dates(granularity, layout, false, progress)
    }

    pub fn apply_dates(
        &mut self,
        granularity: Granularity,
        layout: Layout,
        progress: &Progress,
    ) -> Result<TimelineReport> {
        self.dates(granularity, layout, true, progress)
    }

    pub fn clean(
        &mut self,
        plan: Option<&Path>,
        apply: bool,
        progress: &Progress,
    ) -> Result<CleanReport> {
        progress.check_cancel()?;
        let roots: Vec<PathBuf> = self
            .catalog
            .roots()?
            .into_iter()
            .map(|(_, path)| PathBuf::from(path))
            .collect();
        if !roots.is_empty() {
            fsutil::ensure_out_not_covering_roots(&self.config.out_dir, &roots)?;
        }
        let plan = self.config.plan_path(plan);
        clean::clean(
            &mut self.catalog,
            &CleanOptions {
                plan,
                state: self.config.data_dir.clone(),
                apply,
            },
            progress,
        )
    }

    pub fn undo(&mut self, progress: &Progress) -> Result<UndoReport> {
        progress.check_cancel()?;
        undo::undo(
            &mut self.catalog,
            &self.config.out_dir,
            &self.config.data_dir,
            progress,
        )
    }

    pub fn run(
        &mut self,
        roots: &[PathBuf],
        layout: Layout,
        apply: bool,
        progress: &Progress,
    ) -> Result<RunReport> {
        progress.check_cancel()?;
        let roots = if roots.is_empty() {
            self.config.roots.clone()
        } else {
            roots.to_vec()
        };
        if roots.is_empty() {
            return Err(coded(
                ErrorCode::InvalidInput,
                "run needs at least one scan root",
            ));
        }
        fsutil::ensure_out_not_covering_roots(&self.config.out_dir, &roots)?;
        run::run(
            &mut self.catalog,
            &RunOptions {
                roots,
                out: self.config.out_dir.clone(),
                data_dir: self.config.data_dir.clone(),
                cache_dir: self.config.cache_dir.clone(),
                apply,
                layout,
            },
            progress,
        )
    }

    pub fn operations(&self) -> Result<Vec<crate::catalog::OperationSummary>> {
        self.catalog.operation_summaries()
    }

    pub fn review_groups(&self) -> Result<Vec<crate::review::ReviewGroup>> {
        self.review_groups_for(None)
    }

    fn review_paths(&self, plan: Option<&Path>) -> (PathBuf, PathBuf) {
        (
            self.config.plan_path(plan),
            self.config
                .data_dir
                .join("manifests")
                .join("review.decisions.json"),
        )
    }

    fn annotate_review_groups(&self, groups: &mut [crate::review::ReviewGroup]) -> Result<()> {
        let sigs = self.catalog.load_signatures()?;
        let video_sigs = self.catalog.load_video_signatures()?;
        crate::review::annotate_review_groups(groups, &sigs, &video_sigs);
        Ok(())
    }

    pub fn review_groups_for(
        &self,
        plan: Option<&Path>,
    ) -> Result<Vec<crate::review::ReviewGroup>> {
        let (plan, decisions) = self.review_paths(plan);
        let mut groups = crate::review::load_review_groups(&plan, &decisions)?;
        self.annotate_review_groups(&mut groups)?;
        Ok(groups)
    }

    pub fn review_groups_for_display(
        &self,
        plan: Option<&Path>,
    ) -> Result<(Vec<crate::review::ReviewGroup>, Vec<String>)> {
        let (plan, decisions) = self.review_paths(plan);
        let (mut groups, warnings) = crate::review::load_review_groups_lenient(&plan, &decisions)?;
        self.annotate_review_groups(&mut groups)?;
        Ok((groups, warnings))
    }

    pub fn review_groups_for_update(
        &self,
        plan: Option<&Path>,
    ) -> Result<(Vec<crate::review::ReviewGroup>, Vec<String>)> {
        let (plan, decisions) = self.review_paths(plan);
        let (mut groups, warnings) =
            crate::review::load_review_groups_for_update(&plan, &decisions)?;
        self.annotate_review_groups(&mut groups)?;
        Ok((groups, warnings))
    }

    pub fn save_review_decisions(
        &self,
        plan: Option<&Path>,
        groups: &[crate::review::DecisionGroup],
    ) -> Result<()> {
        let plan_path = self.config.plan_path(plan);
        let text = fs::read_to_string(&plan_path)
            .with_context(|| format!("read plan {}", plan_path.display()))?;
        let plan: Plan = serde_json::from_str(&text)
            .with_context(|| format!("parse plan {}", plan_path.display()))?;
        let decisions = self
            .config
            .data_dir
            .join("manifests")
            .join("review.decisions.json");
        crate::review::save_review_decisions(&decisions, groups, &plan)
    }

    pub fn undo_with_options(
        &mut self,
        op_id: Option<&str>,
        dry_run: bool,
        progress: &Progress,
    ) -> Result<UndoReport> {
        progress.check_cancel()?;
        undo::undo_options(
            &mut self.catalog,
            &self.config.out_dir,
            &self.config.data_dir,
            op_id,
            dry_run,
            progress,
        )
    }

    pub fn undo_operation(&mut self, op_id: &str, progress: &Progress) -> Result<UndoReport> {
        progress.check_cancel()?;
        undo::undo_operation(
            &mut self.catalog,
            &self.config.out_dir,
            &self.config.data_dir,
            op_id,
            progress,
        )
    }

    pub fn audit(&mut self, format: AuditFormat, file: Option<&Path>) -> Result<AuditReport> {
        audit::export(
            &self.catalog,
            &self.config.data_dir,
            format,
            file.map(Path::to_path_buf),
        )
    }

    pub fn eval(&self, set: &Path, progress: &Progress) -> Result<EvalReport> {
        progress.check_cancel()?;
        fsutil::ensure_out_not_covering_roots(
            &self.config.out_dir,
            std::slice::from_ref(&set.to_path_buf()),
        )?;
        let report = eval::evaluate(set, progress)?;
        fsutil::atomic_write(
            &self.config.manifest("eval.json"),
            format!("{}\n", serde_json::to_string_pretty(&report)?).as_bytes(),
        )?;
        Ok(report)
    }

    pub fn doctor(&self, model: Option<&str>) -> Result<DoctorReport> {
        let model = model.unwrap_or(models::default_model);
        let catalog_path = self.config.catalog_path();
        doctor::diagnose(
            &self.catalog,
            &catalog_path,
            &self.config.out_dir,
            &self.config.data_dir,
            model,
            &self.config.model_dir(),
            true,
        )
    }

    pub fn taxonomy_init(&self, file: &Path, force: bool) -> Result<PathBuf> {
        taxonomy::init(file, force)
    }

    pub fn taxonomy_spec(&self, file: &Path) -> Result<taxonomy::TaxonomySpec> {
        taxonomy::load_spec(file)
    }

    pub fn taxonomy_save(
        &self,
        file: &Path,
        spec: &taxonomy::TaxonomySpec,
    ) -> Result<taxonomy::TaxonomySpec> {
        taxonomy::save_spec(file, spec)
    }

    #[cfg(feature = "semantic")]
    pub fn models_fetch(
        &self,
        model: Option<&str>,
        progress: &Progress,
    ) -> Result<crate::models::FetchReport> {
        let model = model.unwrap_or(models::default_model);
        models::fetch(&self.config.model_dir(), model, progress)
    }

    #[cfg(feature = "semantic")]
    pub fn embed(
        &mut self,
        model: Option<&str>,
        limit: Option<usize>,
        batch_size: usize,
        progress: &Progress,
    ) -> Result<crate::embed::EmbedReport> {
        progress.check_cancel()?;
        let model = model.unwrap_or(models::default_model).to_string();
        let opts = crate::embed::EmbedOptions {
            model,
            model_dir: self.config.model_dir(),
            frames_dir: self.config.frames_dir(),
            state: self.config.data_dir.clone(),
            limit,
            batch_size,
        };
        crate::embed::embed(&mut self.catalog, &opts, progress)
    }

    #[cfg(feature = "semantic")]
    pub fn cluster(
        &mut self,
        model: Option<&str>,
        threshold: f32,
        k: usize,
        progress: &Progress,
    ) -> Result<crate::cluster::ClusterReport> {
        progress.check_cancel()?;
        let roots: Vec<PathBuf> = self
            .catalog
            .roots()?
            .into_iter()
            .map(|(_, path)| PathBuf::from(path))
            .collect();
        if !roots.is_empty() {
            fsutil::ensure_out_not_covering_roots(&self.config.out_dir, &roots)?;
        }
        let model = model.unwrap_or(models::default_model).to_string();
        let opts = crate::cluster::ClusterOptions {
            model,
            k,
            threshold,
            out: self.config.out_dir.clone(),
            state: self.config.data_dir.clone(),
            cache_dir: self.config.cache_dir.clone(),
        };
        crate::cluster::cluster(&mut self.catalog, &opts, progress)
    }

    #[cfg(feature = "semantic")]
    pub fn classify(
        &mut self,
        taxonomy: PathBuf,
        model: Option<&str>,
        progress: &Progress,
    ) -> Result<crate::classify::ClassifyReport> {
        progress.check_cancel()?;
        let roots: Vec<PathBuf> = self
            .catalog
            .roots()?
            .into_iter()
            .map(|(_, path)| PathBuf::from(path))
            .collect();
        if !roots.is_empty() {
            fsutil::ensure_out_not_covering_roots(&self.config.out_dir, &roots)?;
        }
        let model = model.unwrap_or(models::default_model).to_string();
        let opts = crate::classify::ClassifyOptions {
            taxonomy,
            model,
            model_dir: self.config.model_dir(),
            frames_dir: self.config.frames_dir(),
            state: self.config.data_dir.clone(),
        };
        crate::classify::classify(&mut self.catalog, &opts, progress)
    }

    #[cfg(feature = "semantic")]
    pub fn organize(
        &mut self,
        taxonomy: PathBuf,
        model: Option<&str>,
        apply: bool,
        progress: &Progress,
    ) -> Result<crate::organize::OrganizeReport> {
        progress.check_cancel()?;
        let roots: Vec<PathBuf> = self
            .catalog
            .roots()?
            .into_iter()
            .map(|(_, path)| PathBuf::from(path))
            .collect();
        if !roots.is_empty() {
            fsutil::ensure_out_not_covering_roots(&self.config.out_dir, &roots)?;
        }
        let model = model.unwrap_or(models::default_model).to_string();
        let opts = crate::organize::OrganizeOptions {
            taxonomy,
            model,
            out: self.config.out_dir.clone(),
            state: self.config.data_dir.clone(),
            apply,
        };
        crate::organize::organize(&mut self.catalog, &opts, progress)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::error_code;
    use crate::progress::{CancelToken, Progress, ProgressEvent};
    use std::sync::{Arc, Mutex};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmpdir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sift-service-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn config_for(dir: &Path) -> CoreConfig {
        CoreConfig::new(dir.join("state"), dir.join("cache"), dir.join("out"))
    }

    #[test]
    fn engine_locks_data_dir_and_releases_on_drop() {
        let dir = tmpdir("lock");
        let config = config_for(&dir);
        let engine = Engine::open(config.clone()).unwrap();
        let err = match Engine::open(config.clone()) {
            Ok(_) => panic!("second engine must not open"),
            Err(err) => err.to_string(),
        };
        assert!(err.contains("catalog busy"), "{err}");
        drop(engine);
        let engine = Engine::open(config).unwrap();
        drop(engine);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn engine_scan_apply_dates_undo_emits_events_and_history() {
        let dir = tmpdir("flow");
        let root = dir.join("root");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("IMG_20240101_011233.jpg"), b"service-data").unwrap();
        let config = config_for(&dir);
        let mut engine = Engine::open(config).unwrap();
        let cancel = CancelToken::new();
        let events: Arc<Mutex<Vec<ProgressEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let progress = Progress::events("scan", &dir.join("state"), cancel, move |event| {
            sink.lock().unwrap().push(event);
        });
        let outcome = engine.scan(std::slice::from_ref(&root), &progress).unwrap();
        assert_eq!(outcome.report.files_found, 1);
        assert!(outcome.errors.is_empty());
        let events = events.lock().unwrap();
        assert!(events.len() >= 4, "events: {}", events.len());
        let op_id = events[0].op_id.clone();
        assert!(!op_id.is_empty());
        assert!(events.iter().all(|event| event.op_id == op_id));
        assert!(events.iter().any(|event| event.phase == "hash"));
        drop(events);

        let outcome = engine
            .dates(Granularity::Month, Layout::Flat, true, &progress)
            .unwrap();
        assert_eq!(outcome.placed, 1);
        assert_eq!(outcome.errors.len(), 0);
        assert!(!root.join("IMG_20240101_011233.jpg").exists());
        let history = engine.history().unwrap();
        assert!(
            history
                .iter()
                .any(|entry| entry.op.starts_with("move:dates:"))
        );
        assert!(history.iter().any(|entry| entry.status == "ok"));

        engine.undo(&progress).unwrap();
        assert!(root.join("IMG_20240101_011233.jpg").exists());
        let history = engine.history().unwrap();
        assert!(history.iter().any(|entry| entry.op == "undo:move"));
        let overview = engine.overview().unwrap();
        assert_eq!(overview.files, 1);
        assert!(overview.history_entries >= 2);
        drop(engine);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cancelled_progress_stops_service_operations() {
        let dir = tmpdir("cancel");
        let root = dir.join("root");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.jpg"), b"x").unwrap();
        let config = config_for(&dir);
        let mut engine = Engine::open(config).unwrap();
        let cancel = CancelToken::new();
        cancel.cancel();
        let progress = Progress::new_with_cancel(
            "scan",
            &dir.join("state"),
            crate::progress::ProgressMode::Never,
            cancel,
        );
        let err = engine
            .scan(std::slice::from_ref(&root), &progress)
            .unwrap_err();
        assert_eq!(error_code(&err), ErrorCode::Cancelled);
        drop(engine);
        fs::remove_dir_all(&dir).unwrap();
    }
}
