//! Stable service layer for desktop, GUI, and future FFI consumers.
//! Owns the data-dir lock and SQLite catalog for one engine session.

use anyhow::{Context, Result};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

use crate::apply::{self, ApplyReport, ReconcileReport};
use crate::audit::{self, AuditFormat, AuditReport};
use crate::catalog::{Catalog, HistoryEntry, RootRecord, Stats};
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
    pub config_dir: Option<PathBuf>,
    pub out_dir: PathBuf,
    /// False means in-place date sorting under each library root's `Sift/` tree.
    pub out_explicit: bool,
    /// Optional library root selector for multi-root catalogs.
    pub root: Option<PathBuf>,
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
            config_dir: None,
            out_dir: out_dir.into(),
            out_explicit: true,
            root: None,
            roots: Vec::new(),
            catalog: None,
            model_dir: None,
            jobs: None,
        }
    }

    pub fn config_dir(&self) -> PathBuf {
        self.config_dir.clone().unwrap_or_else(|| {
            self.data_dir
                .parent()
                .map(|p| p.join("config"))
                .unwrap_or_else(|| self.data_dir.clone())
        })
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

/// Output roots that may contain sift-created files for undo/reconcile.
pub fn allowed_outputs(
    cat: &Catalog,
    explicit_out: Option<&Path>,
    legacy_out: Option<&Path>,
) -> Result<Vec<PathBuf>> {
    if let Some(out) = explicit_out {
        return Ok(vec![fsutil::resolve_existing(out)]);
    }
    let mut outs = cat.managed_dirs()?;
    for (_, root) in cat.roots()? {
        let candidate = fsutil::resolve_existing(&PathBuf::from(&root).join("Sift"));
        if cat.journal_has_dst_under(&candidate)? {
            outs.push(candidate);
        }
    }
    // Legacy default/custom output root remains undoable from in-place default
    // only when journal history points under it.
    if let Some(out) = legacy_out {
        let candidate = fsutil::resolve_existing(out);
        if cat.journal_has_dst_under(&candidate)? {
            outs.push(candidate);
        }
    }
    outs.sort();
    outs.dedup();
    Ok(outs)
}

impl Engine {
    pub fn open(mut config: CoreConfig) -> Result<Self> {
        config.out_dir = fsutil::resolve_existing(&config.out_dir);
        let lock = DataDirLock::acquire(&config.data_dir)?;
        let mut catalog = Catalog::open(&config.catalog_path())?;
        let allowed = allowed_outputs(
            &catalog,
            config.out_explicit.then_some(config.out_dir.as_path()),
            (!config.out_explicit).then_some(config.out_dir.as_path()),
        )?;
        let recovery = apply::reconcile_with_outs(&mut catalog, &allowed)?;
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

    pub fn root_records(&self) -> Result<Vec<RootRecord>> {
        self.catalog.root_records()
    }

    fn root_arg_record(&self) -> Result<Option<RootRecord>> {
        let Some(arg) = &self.config.root else {
            return Ok(None);
        };
        let want = fsutil::resolve_existing(arg);
        let records = self.catalog.root_records()?;
        let found = records.into_iter().find(|r| {
            let rp = fsutil::resolve_existing(Path::new(&r.path));
            rp == want
        });
        match found {
            Some(record) => Ok(Some(record)),
            None => Err(coded(
                ErrorCode::InvalidInput,
                format!(
                    "root {} is not in the catalog; run `sift scan {}` first",
                    want.display(),
                    arg.display()
                ),
            )),
        }
    }

    fn default_root_record(&self) -> Result<Option<RootRecord>> {
        if self.config.root.is_some() {
            return self.root_arg_record();
        }
        let records = self.catalog.root_records()?;
        match records.len() {
            0 => Ok(None),
            1 => Ok(Some(records[0].clone())),
            _ => {
                let list = records
                    .iter()
                    .map(|r| r.path.clone())
                    .collect::<Vec<_>>()
                    .join(", ");
                Err(coded(
                    ErrorCode::InvalidInput,
                    format!("catalog has multiple roots ({list}); pass --root DIR"),
                ))
            }
        }
    }

    fn resolve_managed_output(&mut self, record: &RootRecord, mutate: bool) -> Result<PathBuf> {
        if let Some(existing) = &record.managed_dir
            && !existing.is_empty()
        {
            return Ok(fsutil::resolve_existing(Path::new(existing)));
        }
        let root = PathBuf::from(&record.path);
        let candidate = root.join("Sift");
        let mut case_collision = None;
        if root.is_dir() {
            for entry in fs::read_dir(&root)
                .with_context(|| format!("read root {}", root.display()))?
                .flatten()
            {
                if entry
                    .file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case("Sift")
                {
                    case_collision = Some(entry.path());
                    break;
                }
            }
        }
        if let Some(found) = case_collision {
            let meta = fs::symlink_metadata(&found).ok();
            let is_real_dir = meta
                .as_ref()
                .is_some_and(|m| m.file_type().is_dir() && !m.file_type().is_symlink());
            let found_res = fsutil::resolve_existing(&found);
            let cand_res = fsutil::resolve_existing(&candidate);
            let legacy_owned = found_res == cand_res
                && is_real_dir
                && self.catalog.journal_has_dst_under(&candidate)?;
            if !legacy_owned {
                return Err(coded(
                    ErrorCode::Conflict,
                    format!(
                        "managed directory collision: {} exists and is not owned by sift; rename it or pass --out DIR",
                        found.display()
                    ),
                ));
            }
            if mutate {
                self.catalog.set_managed_dir(&record.id, &candidate)?;
                fs::create_dir_all(&candidate)
                    .with_context(|| format!("create {}", candidate.display()))?;
            }
            return Ok(fsutil::resolve_existing(&candidate));
        }
        if mutate {
            self.catalog.set_managed_dir(&record.id, &candidate)?;
            fs::create_dir_all(&candidate)
                .with_context(|| format!("create {}", candidate.display()))?;
        }
        Ok(fsutil::resolve_existing(&candidate))
    }

    fn output_context(&mut self, mutate: bool) -> Result<(Option<RootRecord>, PathBuf)> {
        if self.config.out_explicit {
            let rec = self.root_arg_record()?;
            return Ok((rec, fsutil::resolve_existing(&self.config.out_dir)));
        }
        let record = self.default_root_record()?.ok_or_else(|| {
            coded(
                ErrorCode::InvalidInput,
                "no library roots in catalog; run `sift scan <root>` first",
            )
        })?;
        let out = self.resolve_managed_output(&record, mutate)?;
        Ok((Some(record), out))
    }

    fn scan_excludes(&self) -> Result<Vec<PathBuf>> {
        let mut excludes = self.catalog.managed_dirs()?;
        if self.config.out_explicit {
            excludes.push(fsutil::resolve_existing(&self.config.out_dir));
        }
        excludes.sort();
        excludes.dedup();
        Ok(excludes)
    }

    fn allowed_outputs(&self) -> Result<Vec<PathBuf>> {
        allowed_outputs(
            &self.catalog,
            self.config
                .out_explicit
                .then_some(self.config.out_dir.as_path()),
            (!self.config.out_explicit).then_some(self.config.out_dir.as_path()),
        )
    }

    fn check_external_out(&self, out: &Path, roots: &[PathBuf]) -> Result<()> {
        if self.config.out_explicit {
            fsutil::ensure_out_not_covering_roots(out, roots)?;
        }
        Ok(())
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
        if self.config.out_explicit {
            fsutil::ensure_out_not_covering_roots(&self.config.out_dir, roots)?;
        }
        let excludes = self.scan_excludes()?;
        let (report, errors) = scan::scan_with_excludes(
            &mut self.catalog,
            roots,
            &excludes,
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
        let (root_rec, out) = self.output_context(false)?;
        let mut excludes = vec![out];
        excludes.extend(self.catalog.managed_dirs()?);
        excludes.sort();
        excludes.dedup();
        let root_filter = root_rec.as_ref().map(|r| PathBuf::from(&r.path));
        let plan = dedup::plan_with_options(
            &mut self.catalog,
            kinds,
            &self.config.frames_dir(),
            &excludes,
            root_filter.as_deref(),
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
        let (_, preview_out) = self.output_context(false)?;
        let roots: Vec<PathBuf> = self
            .catalog
            .roots()?
            .into_iter()
            .map(|(_, path)| PathBuf::from(path))
            .collect();
        if !roots.is_empty() {
            self.check_external_out(&preview_out, &roots)?;
        }
        let plan_path = self.config.plan_path(plan);
        let text = fs::read_to_string(&plan_path)
            .with_context(|| format!("read plan {}", plan_path.display()))?;
        let parsed: Plan = serde_json::from_str(&text)
            .with_context(|| format!("parse plan {}", plan_path.display()))?;
        if apply {
            dedup::validate_plan(&parsed, &self.catalog)?;
        }
        let (_, out) = self.output_context(apply)?;
        if apply {
            apply::apply(
                &mut self.catalog,
                &parsed,
                &out,
                &self.config.data_dir,
                progress,
            )
        } else {
            apply::preview(
                &mut self.catalog,
                &parsed,
                &out,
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
        self.dates_with_plan(granularity, layout, apply, None, progress)
    }

    pub fn dates_with_plan(
        &mut self,
        granularity: Granularity,
        layout: Layout,
        apply: bool,
        plan: Option<&Path>,
        progress: &Progress,
    ) -> Result<TimelineReport> {
        progress.check_cancel()?;
        let expected = match plan {
            Some(path) => {
                let text = fs::read_to_string(path)
                    .with_context(|| format!("read dates plan {}", path.display()))?;
                let value: serde_json::Value = serde_json::from_str(&text)
                    .with_context(|| format!("parse dates plan {}", path.display()))?;
                let digest = value
                    .get("digest")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        coded(
                            ErrorCode::InvalidInput,
                            format!("dates plan {} has no digest", path.display()),
                        )
                    })?;
                Some(digest.to_string())
            }
            None => None,
        };
        let (root_rec, mut out) = self.output_context(false)?;
        let roots: Vec<PathBuf> = self
            .catalog
            .roots()?
            .into_iter()
            .map(|(_, path)| PathBuf::from(path))
            .collect();
        if !roots.is_empty() {
            self.check_external_out(&out, &roots)?;
        }
        let root_filter = root_rec.as_ref().map(|r| PathBuf::from(&r.path));
        if apply && !self.config.out_explicit && expected.is_some() {
            // Validate the reviewed plan and compute the digest before creating or
            // recording a managed output directory.
            timeline::build_with_options(
                &mut self.catalog,
                &timeline::TimelineOptions {
                    out: &out,
                    state: &self.config.data_dir,
                    granularity,
                    layout,
                    apply: false,
                    root_filter: root_filter.as_deref(),
                    managed_out: !self.config.out_explicit,
                    expected_digest: expected.as_deref(),
                },
                progress,
            )?;
            let (_, managed) = self.output_context(true)?;
            out = managed;
        } else if apply && !self.config.out_explicit {
            let (_, managed) = self.output_context(true)?;
            out = managed;
        }
        timeline::build_with_options(
            &mut self.catalog,
            &timeline::TimelineOptions {
                out: &out,
                state: &self.config.data_dir,
                granularity,
                layout,
                apply,
                root_filter: root_filter.as_deref(),
                managed_out: !self.config.out_explicit,
                expected_digest: expected.as_deref(),
            },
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
            self.check_external_out(&self.config.out_dir, &roots)?;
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
        let outs = self.allowed_outputs()?;
        undo::undo_with_outs(&mut self.catalog, &outs, &self.config.data_dir, progress)
    }

    pub fn run(
        &mut self,
        roots: &[PathBuf],
        layout: Layout,
        apply: bool,
        progress: &Progress,
    ) -> Result<RunReport> {
        self.run_with_granularity(roots, Granularity::Week, layout, apply, progress)
    }

    pub fn run_with_granularity(
        &mut self,
        roots: &[PathBuf],
        granularity: Granularity,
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
        let (out, root_filter, managed_out) = if self.config.out_explicit {
            fsutil::ensure_out_not_covering_roots(&self.config.out_dir, &roots)?;
            (self.config.out_dir.clone(), None, false)
        } else {
            if roots.len() != 1 {
                return Err(coded(
                    ErrorCode::InvalidInput,
                    "in-place sort supports one root per run; pass one root or --out DIR for a shared destination",
                ));
            }
            self.catalog.add_roots(&roots)?;
            let want = fsutil::resolve_existing(&roots[0]);
            let record = self
                .catalog
                .root_records()?
                .into_iter()
                .find(|r| fsutil::resolve_existing(Path::new(&r.path)) == want)
                .ok_or_else(|| {
                    coded(
                        ErrorCode::InvalidInput,
                        format!("root {} is not in the catalog", roots[0].display()),
                    )
                })?;
            let out = self.resolve_managed_output(&record, apply)?;
            (out, Some(PathBuf::from(&record.path)), true)
        };
        run::run(
            &mut self.catalog,
            &RunOptions {
                roots,
                out,
                data_dir: self.config.data_dir.clone(),
                cache_dir: self.config.cache_dir.clone(),
                apply,
                granularity,
                layout,
                managed_out,
                root_filter,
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
        let outs = self.allowed_outputs()?;
        undo::undo_options_with_outs(
            &mut self.catalog,
            &outs,
            &self.config.data_dir,
            op_id,
            dry_run,
            progress,
        )
    }

    pub fn undo_operation(&mut self, op_id: &str, progress: &Progress) -> Result<UndoReport> {
        progress.check_cancel()?;
        let outs = self.allowed_outputs()?;
        undo::undo_operation_with_outs(
            &mut self.catalog,
            &outs,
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
        if self.config.out_explicit {
            fsutil::ensure_out_not_covering_roots(
                &self.config.out_dir,
                std::slice::from_ref(&set.to_path_buf()),
            )?;
        }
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
        let config_dir = self.config.config_dir();
        doctor::diagnose(
            &self.catalog,
            &catalog_path,
            &self.config.out_dir,
            &self.config.data_dir,
            &config_dir,
            self.config.out_explicit,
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
        let (_, out) = self.output_context(true)?;
        let roots: Vec<PathBuf> = self
            .catalog
            .roots()?
            .into_iter()
            .map(|(_, path)| PathBuf::from(path))
            .collect();
        if !roots.is_empty() {
            self.check_external_out(&out, &roots)?;
        }
        let model = model.unwrap_or(models::default_model).to_string();
        let opts = crate::cluster::ClusterOptions {
            model,
            k,
            threshold,
            out,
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
        if !roots.is_empty() && self.config.out_explicit {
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
        let (_, out) = self.output_context(apply)?;
        let roots: Vec<PathBuf> = self
            .catalog
            .roots()?
            .into_iter()
            .map(|(_, path)| PathBuf::from(path))
            .collect();
        if !roots.is_empty() {
            self.check_external_out(&out, &roots)?;
        }
        let model = model.unwrap_or(models::default_model).to_string();
        let opts = crate::organize::OrganizeOptions {
            taxonomy,
            model,
            out,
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
