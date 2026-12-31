use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use uuid::Uuid;

use crate::canonical::blake3_digest;
use crate::error::{ErrorCode, coded};
use crate::fsutil;
use crate::library::{Library, validate_plan_id, validate_time_zone};
use crate::paths::RelPath;

pub const PLAN_SCHEMA: &str = "sift.plan";
pub const PLAN_SCHEMA_VERSION: u32 = 1;
pub const PLAN_DIGEST_DOMAIN: &str = "sift.plan.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanKind {
    Sort,
    Dedup,
    Clean,
    Materialize,
    Undo,
}

impl PlanKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sort => "sort",
            Self::Dedup => "dedup",
            Self::Clean => "clean",
            Self::Materialize => "materialize",
            Self::Undo => "undo",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanMode {
    #[serde(rename = "date.calendar")]
    DateCalendar,
    #[serde(rename = "date.smart_days")]
    DateSmartDays,
    #[serde(rename = "events")]
    Events,
    #[serde(rename = "location")]
    Location,
    #[serde(rename = "camera")]
    Camera,
    #[serde(rename = "type")]
    Type,
    #[serde(rename = "extension")]
    Extension,
    #[serde(rename = "any_files.date_calendar")]
    AnyFilesDateCalendar,
    #[serde(rename = "any_files.date_smart_days")]
    AnyFilesDateSmartDays,
    #[serde(rename = "materialize.tags")]
    MaterializeTags,
    #[serde(rename = "materialize.groups")]
    MaterializeGroups,
}

impl PlanMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DateCalendar => "date.calendar",
            Self::DateSmartDays => "date.smart_days",
            Self::Events => "events",
            Self::Location => "location",
            Self::Camera => "camera",
            Self::Type => "type",
            Self::Extension => "extension",
            Self::AnyFilesDateCalendar => "any_files.date_calendar",
            Self::AnyFilesDateSmartDays => "any_files.date_smart_days",
            Self::MaterializeTags => "materialize.tags",
            Self::MaterializeGroups => "materialize.groups",
        }
    }

    pub fn tree_prefix(self) -> &'static str {
        match self {
            Self::DateCalendar => "Sift/Dates/",
            Self::DateSmartDays => "Sift/Dates/SmartDays/",
            Self::Events => "Sift/Events/",
            Self::Location => "Sift/Locations/",
            Self::Camera => "Sift/Cameras/",
            Self::Type => "Sift/Types/",
            Self::Extension => "Sift/Extensions/",
            Self::AnyFilesDateCalendar => "Sift/AnyFiles/",
            Self::AnyFilesDateSmartDays => "Sift/AnyFiles/SmartDays/",
            Self::MaterializeTags => "Sift/Tags/",
            Self::MaterializeGroups => "Sift/Groups/",
        }
    }

    pub fn is_date(self) -> bool {
        matches!(
            self,
            Self::DateCalendar
                | Self::DateSmartDays
                | Self::AnyFilesDateCalendar
                | Self::AnyFilesDateSmartDays
        )
    }

    pub fn is_all_files(self) -> bool {
        matches!(
            self,
            Self::Extension | Self::AnyFilesDateCalendar | Self::AnyFilesDateSmartDays
        )
    }

    pub fn is_smart_days(self) -> bool {
        matches!(self, Self::DateSmartDays | Self::AnyFilesDateSmartDays)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileDateSource {
    Modified,
    Created,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Granularity {
    Year,
    Month,
    Week,
}

impl Granularity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Year => "year",
            Self::Month => "month",
            Self::Week => "week",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    Flat,
    Preserve,
}

impl Layout {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::Preserve => "preserve",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanOptions {
    pub granularity: Option<Granularity>,
    pub layout: Option<Layout>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
    #[serde(default)]
    pub day_names: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap_hours: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_files: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date_source: Option<FileDateSource>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanIssue {
    pub code: String,
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathScope {
    #[default]
    Library,
    External,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanGroup {
    pub group_id: String,
    pub label: String,
    pub destination: RelPath,
    pub editable: bool,
    pub mergeable: bool,
    pub item_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanAction {
    Move,
    Copy,
    Link,
    RemoveCopy,
    RemoveLink,
    Skip,
    Exclude,
    InPlace,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanItem {
    pub item_id: String,
    pub source: RelPath,
    #[serde(default)]
    pub source_scope: PathScope,
    pub kind: String,
    pub content_hash: String,
    pub size: u64,
    pub mtime_ns: i64,
    pub capture_date: Option<String>,
    pub capture_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture_datetime: Option<String>,
    pub group_id: Option<String>,
    pub destination: RelPath,
    #[serde(default)]
    pub destination_scope: PathScope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_external: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination_external: Option<String>,
    pub action: PlanAction,
    pub reason: String,
    #[serde(default)]
    pub warnings: Vec<String>,
}

impl PlanItem {
    pub fn source_key(&self) -> String {
        self.source_external
            .clone()
            .unwrap_or_else(|| self.source.as_str().to_string())
    }

    pub fn destination_key(&self) -> String {
        self.destination_external
            .clone()
            .unwrap_or_else(|| self.destination.as_str().to_string())
    }

    pub fn source_abs(&self, root: &Path) -> std::path::PathBuf {
        self.source_external
            .as_ref()
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| self.source.to_path(root))
    }

    pub fn destination_abs(&self, root: &Path) -> std::path::PathBuf {
        self.destination_external
            .as_ref()
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| self.destination.to_path(root))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanStatus {
    Sealed,
    Applying,
    Applied,
    Partial,
    Failed,
    Stopped,
    Discarded,
    Superseded,
    Expired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DedupThresholds {
    pub resized_max_bits: u32,
    pub resized_max_mad_micros: u32,
    pub aspect_tolerance_micros: u32,
    pub similar_max_bits: u32,
    pub video_max_bits: u32,
    pub video_max_mad_micros: u32,
    pub video_aspect_tolerance_micros: u32,
    pub degenerate_bits: u32,
}

impl Default for DedupThresholds {
    fn default() -> Self {
        use crate::dedup;
        Self {
            resized_max_bits: dedup::resized_max_bits,
            resized_max_mad_micros: (dedup::resized_max_mad * 1_000_000.0).round() as u32,
            aspect_tolerance_micros: (dedup::aspect_tolerance * 1_000_000.0).round() as u32,
            similar_max_bits: dedup::similar_max_bits,
            video_max_bits: dedup::video_max_bits,
            video_max_mad_micros: (dedup::video_max_mad * 1_000_000.0).round() as u32,
            video_aspect_tolerance_micros: (dedup::video_aspect_tolerance * 1_000_000.0).round()
                as u32,
            degenerate_bits: 6,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DedupFileRef {
    pub path: RelPath,
    pub size: u64,
    pub mtime_ns: i64,
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DedupGroup {
    pub group_id: String,
    pub kind: String,
    pub hash: String,
    pub keeper: DedupFileRef,
    pub copies: Vec<DedupFileRef>,
    pub review_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DedupPlanBody {
    pub policy_version: u32,
    pub algorithm_version: u32,
    pub kinds: Vec<String>,
    pub scan_roots: Vec<String>,
    pub thresholds: DedupThresholds,
    pub files_in_groups: usize,
    pub copies: usize,
    pub bytes_reclaimable: u64,
    pub groups: Vec<DedupGroup>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CleanItem {
    pub item_id: String,
    pub group_id: String,
    pub group_kind: String,
    pub source: RelPath,
    pub content_hash: String,
    pub size: u64,
    pub mtime_ns: i64,
    pub keeper: RelPath,
    pub keeper_hash: String,
    pub keeper_size: u64,
    pub keeper_mtime_ns: i64,
    pub trash_id: String,
    pub trash_path: RelPath,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CleanPlanBody {
    pub dedup_plan_id: String,
    pub dedup_plan_digest: String,
    pub review_digest: String,
    pub keepers: Vec<RelPath>,
    pub items: Vec<CleanItem>,
    pub count: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestoreItem {
    pub item_id: String,
    pub trash_id: String,
    pub original: RelPath,
    pub trash_path: RelPath,
    pub content_hash: String,
    pub size: u64,
    pub mtime_ns: i64,
    pub action: PlanAction,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestorePlanBody {
    pub items: Vec<RestoreItem>,
    pub clean_plan_id: Option<String>,
    pub clean_operation_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterializeMeta {
    pub model_id: String,
    pub model_revision: String,
    pub recipe_id: String,
    pub taxonomy_hash: Option<String>,
    pub view_id: String,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanFile {
    pub schema: String,
    pub schema_version: u32,
    pub plan_id: String,
    pub kind: PlanKind,
    pub created_at: String,
    pub core_version: String,
    pub library_id: String,
    pub base_revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo_of: Option<String>,
    pub mode: Option<PlanMode>,
    pub options: Option<PlanOptions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub materialize: Option<MaterializeMeta>,
    pub groups: Vec<PlanGroup>,
    pub items: Vec<PlanItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<PlanIssue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dedup: Option<DedupPlanBody>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clean: Option<CleanPlanBody>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore: Option<RestorePlanBody>,
    pub warnings: Vec<String>,
    pub status: PlanStatus,
    pub operation_id: Option<String>,
    pub digest: String,
}

#[derive(Serialize)]
struct SignedPlan<'a> {
    schema: &'a str,
    schema_version: u32,
    kind: PlanKind,
    library_id: &'a str,
    base_revision: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    undo_of: Option<&'a str>,
    mode: Option<PlanMode>,
    options: Option<&'a PlanOptions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    materialize: Option<&'a MaterializeMeta>,
    groups: &'a [PlanGroup],
    items: &'a [PlanItem],
    #[serde(skip_serializing_if = "slice_is_empty")]
    issues: &'a [PlanIssue],
    #[serde(skip_serializing_if = "Option::is_none")]
    dedup: Option<&'a DedupPlanBody>,
    #[serde(skip_serializing_if = "Option::is_none")]
    clean: Option<&'a CleanPlanBody>,
    #[serde(skip_serializing_if = "Option::is_none")]
    restore: Option<&'a RestorePlanBody>,
    warnings: &'a [String],
}

fn slice_is_empty<T>(v: &[T]) -> bool {
    v.is_empty()
}

impl PlanFile {
    pub fn signed_digest(&self) -> Result<String> {
        blake3_digest(
            PLAN_DIGEST_DOMAIN,
            &SignedPlan {
                schema: &self.schema,
                schema_version: self.schema_version,
                kind: self.kind,
                library_id: &self.library_id,
                base_revision: self.base_revision,
                undo_of: self.undo_of.as_deref(),
                mode: self.mode,
                options: self.options.as_ref(),
                materialize: self.materialize.as_ref(),
                groups: &self.groups,
                items: &self.items,
                issues: &self.issues,
                dedup: self.dedup.as_ref(),
                clean: self.clean.as_ref(),
                restore: self.restore.as_ref(),
                warnings: &self.warnings,
            },
        )
    }

    pub fn seal(&mut self) -> Result<()> {
        self.digest = self.signed_digest()?;
        Ok(())
    }

    pub fn new_sort(
        library_id: &str,
        base_revision: u64,
        mode: PlanMode,
        options: PlanOptions,
        groups: Vec<PlanGroup>,
        items: Vec<PlanItem>,
        warnings: Vec<String>,
    ) -> Result<Self> {
        let mut plan = Self {
            schema: PLAN_SCHEMA.to_string(),
            schema_version: PLAN_SCHEMA_VERSION,
            plan_id: format!("p-{}", Uuid::new_v4().simple()),
            kind: PlanKind::Sort,
            created_at: crate::library::now_rfc3339()?,
            core_version: env!("CARGO_PKG_VERSION").to_string(),
            library_id: library_id.to_string(),
            base_revision,
            undo_of: None,
            mode: Some(mode),
            options: Some(options),
            materialize: None,
            groups,
            items,
            issues: Vec::new(),
            dedup: None,
            clean: None,
            restore: None,
            warnings,
            status: PlanStatus::Sealed,
            operation_id: None,
            digest: String::new(),
        };
        plan.seal()?;
        plan.validate_shape()?;
        Ok(plan)
    }

    pub fn new_dedup(
        library_id: &str,
        base_revision: u64,
        body: DedupPlanBody,
        warnings: Vec<String>,
    ) -> Result<Self> {
        let mut plan = Self {
            schema: PLAN_SCHEMA.to_string(),
            schema_version: PLAN_SCHEMA_VERSION,
            plan_id: format!("p-{}", Uuid::new_v4().simple()),
            kind: PlanKind::Dedup,
            created_at: crate::library::now_rfc3339()?,
            core_version: env!("CARGO_PKG_VERSION").to_string(),
            library_id: library_id.to_string(),
            base_revision,
            undo_of: None,
            mode: None,
            options: None,
            materialize: None,
            groups: Vec::new(),
            items: Vec::new(),
            issues: Vec::new(),
            dedup: Some(body),
            clean: None,
            restore: None,
            warnings,
            status: PlanStatus::Sealed,
            operation_id: None,
            digest: String::new(),
        };
        plan.seal()?;
        plan.validate_shape()?;
        Ok(plan)
    }

    pub fn new_clean(
        library_id: &str,
        base_revision: u64,
        body: CleanPlanBody,
        warnings: Vec<String>,
    ) -> Result<Self> {
        let mut plan = Self {
            schema: PLAN_SCHEMA.to_string(),
            schema_version: PLAN_SCHEMA_VERSION,
            plan_id: format!("p-{}", Uuid::new_v4().simple()),
            kind: PlanKind::Clean,
            created_at: crate::library::now_rfc3339()?,
            core_version: env!("CARGO_PKG_VERSION").to_string(),
            library_id: library_id.to_string(),
            base_revision,
            undo_of: None,
            mode: None,
            options: None,
            materialize: None,
            groups: Vec::new(),
            items: Vec::new(),
            issues: Vec::new(),
            dedup: None,
            clean: Some(body),
            restore: None,
            warnings,
            status: PlanStatus::Sealed,
            operation_id: None,
            digest: String::new(),
        };
        plan.seal()?;
        plan.validate_shape()?;
        Ok(plan)
    }

    pub fn new_restore(
        library_id: &str,
        base_revision: u64,
        body: RestorePlanBody,
        undo_of: Option<String>,
        warnings: Vec<String>,
    ) -> Result<Self> {
        let mut plan = Self {
            schema: PLAN_SCHEMA.to_string(),
            schema_version: PLAN_SCHEMA_VERSION,
            plan_id: format!("p-{}", Uuid::new_v4().simple()),
            kind: PlanKind::Undo,
            created_at: crate::library::now_rfc3339()?,
            core_version: env!("CARGO_PKG_VERSION").to_string(),
            library_id: library_id.to_string(),
            base_revision,
            undo_of,
            mode: None,
            options: None,
            materialize: None,
            groups: Vec::new(),
            items: Vec::new(),
            issues: Vec::new(),
            dedup: None,
            clean: None,
            restore: Some(body),
            warnings,
            status: PlanStatus::Sealed,
            operation_id: None,
            digest: String::new(),
        };
        plan.seal()?;
        plan.validate_shape()?;
        Ok(plan)
    }

    pub fn new_materialize(
        library_id: &str,
        base_revision: u64,
        mode: PlanMode,
        meta: MaterializeMeta,
        groups: Vec<PlanGroup>,
        items: Vec<PlanItem>,
        warnings: Vec<String>,
    ) -> Result<Self> {
        let mut plan = Self {
            schema: PLAN_SCHEMA.to_string(),
            schema_version: PLAN_SCHEMA_VERSION,
            plan_id: format!("p-{}", Uuid::new_v4().simple()),
            kind: PlanKind::Materialize,
            created_at: crate::library::now_rfc3339()?,
            core_version: env!("CARGO_PKG_VERSION").to_string(),
            library_id: library_id.to_string(),
            base_revision,
            undo_of: None,
            mode: Some(mode),
            options: None,
            materialize: Some(meta),
            groups,
            items,
            issues: Vec::new(),
            dedup: None,
            clean: None,
            restore: None,
            warnings,
            status: PlanStatus::Sealed,
            operation_id: None,
            digest: String::new(),
        };
        plan.seal()?;
        plan.validate_shape()?;
        Ok(plan)
    }

    pub fn new_sort_with_issues(
        library_id: &str,
        base_revision: u64,
        mode: PlanMode,
        options: PlanOptions,
        groups: Vec<PlanGroup>,
        items: Vec<PlanItem>,
        warnings: Vec<String>,
        issues: Vec<PlanIssue>,
    ) -> Result<Self> {
        let mut plan = Self::new_sort(
            library_id,
            base_revision,
            mode,
            options,
            groups,
            items,
            warnings,
        )?;
        plan.issues = issues;
        plan.seal()?;
        plan.validate_shape()?;
        Ok(plan)
    }

    pub fn new_undo(
        library_id: &str,
        base_revision: u64,
        undo_of: &str,
        items: Vec<PlanItem>,
        warnings: Vec<String>,
    ) -> Result<Self> {
        let mut plan = Self {
            schema: PLAN_SCHEMA.to_string(),
            schema_version: PLAN_SCHEMA_VERSION,
            plan_id: format!("p-{}", Uuid::new_v4().simple()),
            kind: PlanKind::Undo,
            created_at: crate::library::now_rfc3339()?,
            core_version: env!("CARGO_PKG_VERSION").to_string(),
            library_id: library_id.to_string(),
            base_revision,
            undo_of: Some(undo_of.to_string()),
            mode: None,
            options: None,
            materialize: None,
            groups: Vec::new(),
            items,
            issues: Vec::new(),
            dedup: None,
            clean: None,
            restore: None,
            warnings,
            status: PlanStatus::Sealed,
            operation_id: None,
            digest: String::new(),
        };
        plan.seal()?;
        plan.validate_shape()?;
        Ok(plan)
    }

    pub fn validate_shape(&self) -> Result<()> {
        if self.schema != PLAN_SCHEMA {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!("unknown plan schema: {}", self.schema)
            ));
        }
        if self.schema_version != PLAN_SCHEMA_VERSION {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!("unsupported plan schema version: {}", self.schema_version)
            ));
        }
        validate_plan_id(&self.plan_id)?;
        match self.kind {
            PlanKind::Sort => {
                if self.dedup.is_some()
                    || self.clean.is_some()
                    || self.restore.is_some()
                    || self.undo_of.is_some()
                {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "sort plan cannot carry dedup, clean, restore, or undo metadata"
                    ));
                }
                let (Some(mode), Some(options)) = (self.mode, self.options.as_ref()) else {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "sort plans need mode and options"
                    ));
                };
                if mode.is_date() || mode == PlanMode::Events {
                    let Some(zone) = options.time_zone.as_deref() else {
                        bail!(coded(
                            ErrorCode::InvalidInput,
                            "this mode needs a library time zone"
                        ));
                    };
                    validate_time_zone(zone)?;
                } else if options.time_zone.is_some() {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "this mode cannot have a time zone"
                    ));
                }
                if mode != PlanMode::Events
                    && (options.gap_hours.is_some() || options.min_files.is_some())
                {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "gap_hours and min_files are events options"
                    ));
                }
                if mode.is_all_files() && mode.is_date() {
                    if options.date_source.is_none() {
                        bail!(coded(
                            ErrorCode::InvalidInput,
                            "Date, all files needs a file date source"
                        ));
                    }
                } else if options.date_source.is_some() {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "date_source is only for Date, all files"
                    ));
                }
                match mode {
                    PlanMode::DateCalendar | PlanMode::AnyFilesDateCalendar => {
                        if options.granularity.is_none() || options.layout.is_none() {
                            bail!(coded(
                                ErrorCode::InvalidInput,
                                "calendar date mode needs granularity and layout"
                            ));
                        }
                        if !options.day_names.is_empty() {
                            bail!(coded(
                                ErrorCode::InvalidInput,
                                "calendar date mode cannot have day names"
                            ));
                        }
                        if mode == PlanMode::AnyFilesDateCalendar
                            && options.layout != Some(Layout::Flat)
                        {
                            bail!(coded(
                                ErrorCode::InvalidInput,
                                "Date, all files supports only flat layout"
                            ));
                        }
                    }
                    PlanMode::DateSmartDays | PlanMode::AnyFilesDateSmartDays => {
                        if options.layout != Some(Layout::Flat) || options.granularity.is_some() {
                            bail!(coded(
                                ErrorCode::InvalidInput,
                                "Busy days supports only flat layout and no calendar granularity"
                            ));
                        }
                        if mode == PlanMode::AnyFilesDateSmartDays && !options.day_names.is_empty()
                        {
                            bail!(coded(
                                ErrorCode::InvalidInput,
                                "Date, all files does not accept day names"
                            ));
                        }
                    }
                    PlanMode::Events => {
                        let gap = options.gap_hours.ok_or_else(|| {
                            coded(ErrorCode::InvalidInput, "events needs gap_hours")
                        })?;
                        let minimum = options.min_files.ok_or_else(|| {
                            coded(ErrorCode::InvalidInput, "events needs min_files")
                        })?;
                        if !(1..=168).contains(&gap) || !(2..=1000).contains(&minimum) {
                            bail!(coded(
                                ErrorCode::InvalidInput,
                                "events gap_hours or min_files is out of range"
                            ));
                        }
                        if !options.day_names.is_empty()
                            || options.granularity.is_some()
                            || options.layout.is_some()
                        {
                            bail!(coded(
                                ErrorCode::InvalidInput,
                                "events options contain fields from another mode"
                            ));
                        }
                    }
                    PlanMode::MaterializeTags | PlanMode::MaterializeGroups => {
                        bail!(coded(
                            ErrorCode::InvalidInput,
                            "sort plans cannot use materialization mode"
                        ));
                    }
                    PlanMode::Location
                    | PlanMode::Camera
                    | PlanMode::Type
                    | PlanMode::Extension => {
                        if options.granularity.is_some()
                            || options.layout.is_some()
                            || !options.day_names.is_empty()
                        {
                            bail!(coded(
                                ErrorCode::InvalidInput,
                                "mode has unexpected options"
                            ));
                        }
                    }
                }
            }
            PlanKind::Dedup => {
                if self.mode.is_some()
                    || self.options.is_some()
                    || !self.groups.is_empty()
                    || !self.items.is_empty()
                    || self.clean.is_some()
                    || self.restore.is_some()
                    || self.undo_of.is_some()
                {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "dedup plan has fields that belong to another plan kind"
                    ));
                }
                let Some(body) = self.dedup.as_ref() else {
                    bail!(coded(ErrorCode::InvalidInput, "dedup plan is missing body"));
                };
                validate_dedup_body(body)?;
            }
            PlanKind::Clean => {
                if self.mode.is_some()
                    || self.options.is_some()
                    || !self.groups.is_empty()
                    || !self.items.is_empty()
                    || self.dedup.is_some()
                    || self.restore.is_some()
                    || self.undo_of.is_some()
                {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "clean plan has fields that belong to another plan kind"
                    ));
                }
                let Some(body) = self.clean.as_ref() else {
                    bail!(coded(ErrorCode::InvalidInput, "clean plan is missing body"));
                };
                validate_clean_body(body)?;
            }
            PlanKind::Materialize => {
                let (Some(mode), Some(meta)) = (self.mode, self.materialize.as_ref()) else {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "materialization plans need mode and metadata"
                    ));
                };
                if self.options.is_some()
                    || self.dedup.is_some()
                    || self.clean.is_some()
                    || self.restore.is_some()
                    || self.undo_of.is_some()
                {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "materialization plan has unexpected fields"
                    ));
                }
                if meta.model_id.is_empty() || meta.recipe_id.is_empty() || meta.view_id.is_empty()
                {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "materialization metadata is incomplete"
                    ));
                }
                let prefix = match mode {
                    PlanMode::MaterializeTags => {
                        if meta.taxonomy_hash.as_deref().unwrap_or("").is_empty() {
                            bail!(coded(
                                ErrorCode::InvalidInput,
                                "tag materialization needs taxonomy hash"
                            ));
                        }
                        "Sift/Tags/"
                    }
                    PlanMode::MaterializeGroups => "Sift/Groups/",
                    _ => bail!(coded(
                        ErrorCode::InvalidInput,
                        "materialization plan has date mode"
                    )),
                };
                for item in &self.items {
                    if !matches!(
                        item.action,
                        PlanAction::Copy | PlanAction::Link | PlanAction::Blocked
                    ) {
                        bail!(coded(
                            ErrorCode::InvalidInput,
                            "materialization items must copy, link, or block"
                        ));
                    }
                    if !item.destination.as_str().starts_with(prefix) {
                        bail!(coded(
                            ErrorCode::InvalidInput,
                            "materialization destination outside prefix"
                        ));
                    }
                }
            }
            PlanKind::Undo => {
                if self.mode.is_some()
                    || self.options.is_some()
                    || self.materialize.is_some()
                    || self.dedup.is_some()
                    || self.clean.is_some()
                {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "undo plan has fields that belong to another plan kind"
                    ));
                }
                if let Some(body) = self.restore.as_ref() {
                    if !self.items.is_empty() || !self.groups.is_empty() {
                        bail!(coded(
                            ErrorCode::InvalidInput,
                            "restore undo plan cannot also contain move items"
                        ));
                    }
                    validate_restore_body(body)?;
                } else {
                    if self
                        .undo_of
                        .as_deref()
                        .is_none_or(|operation| operation.is_empty())
                    {
                        bail!(coded(
                            ErrorCode::InvalidInput,
                            "undo plans need the operation they reverse"
                        ));
                    }
                }
            }
        }
        let mut group_ids = HashSet::new();
        for group in &self.groups {
            if !group_ids.insert(group.group_id.as_str()) {
                bail!(coded(ErrorCode::InvalidInput, "duplicate group id in plan"));
            }
        }
        let mut item_ids = HashSet::new();
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for item in &self.items {
            if !item_ids.insert(item.item_id.as_str()) {
                bail!(coded(ErrorCode::InvalidInput, "duplicate item id in plan"));
            }
            if self.kind == PlanKind::Sort {
                let mode = self.mode.expect("sort plan has mode");
                let needs_destination = matches!(
                    item.action,
                    PlanAction::Move | PlanAction::Copy | PlanAction::InPlace | PlanAction::Blocked
                );
                if needs_destination && !item.destination.as_str().starts_with(mode.tree_prefix()) {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        format!(
                            "mode destination is outside {}: {}",
                            mode.tree_prefix(),
                            item.destination
                        )
                    ));
                }
                if mode.is_smart_days()
                    && matches!(mode, PlanMode::DateSmartDays)
                    && !item
                        .destination
                        .as_str()
                        .starts_with("Sift/Dates/SmartDays/")
                {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "Busy days destination is not in SmartDays"
                    ));
                }
            }
            if item.source_scope == PathScope::External {
                if item.source_external.is_none()
                    || item
                        .source_external
                        .as_deref()
                        .is_none_or(|p| !std::path::Path::new(p).is_absolute())
                {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "external source needs an absolute path"
                    ));
                }
            } else if item.source_external.is_some() {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    "library source cannot have an external path"
                ));
            }
            if item.destination_scope == PathScope::External {
                if item.destination_external.is_none()
                    || item
                        .destination_external
                        .as_deref()
                        .is_none_or(|p| !std::path::Path::new(p).is_absolute())
                {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "external destination needs an absolute path"
                    ));
                }
            } else if item.destination_external.is_some() {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    "library destination cannot have an external path"
                ));
            }
            if let Some(group) = &item.group_id {
                if !group_ids.contains(group.as_str()) {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        format!("item {} references missing group {group}", item.item_id)
                    ));
                }
                *counts.entry(group.as_str()).or_default() += 1;
            }
        }
        for group in &self.groups {
            let actual = counts.get(group.group_id.as_str()).copied().unwrap_or(0);
            if actual != group.item_count {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    format!(
                        "group {} has item_count {} but contains {actual} items",
                        group.group_id, group.item_count
                    )
                ));
            }
        }
        let actual = self.signed_digest()?;
        if self.digest != actual {
            bail!(coded(
                ErrorCode::SourceChanged,
                "plan digest does not match its sealed content; the plan is stale or was edited"
            ));
        }
        Ok(())
    }

    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let plan: Self = serde_json::from_slice(bytes)
            .map_err(|e| coded(ErrorCode::InvalidInput, format!("invalid sift plan: {e}")))?;
        plan.validate_shape()?;
        Ok(plan)
    }
}

pub fn load_plan_file(path: &Path) -> Result<PlanFile> {
    if path.file_name().and_then(|n| n.to_str()) == Some("dates.plan.json") {
        bail!(coded(
            ErrorCode::InvalidInput,
            "legacy dates.plan.json is not a 1.0 plan; it is not read or applied"
        ));
    }
    let bytes = fs::read(path).with_context(|| format!("read plan {}", path.display()))?;
    PlanFile::parse(&bytes)
}

pub fn load_stored_plan(library: &Library, plan_id: &str) -> Result<PlanFile> {
    let path = library.plan_path(plan_id)?;
    if !path.is_file() {
        bail!(coded(
            ErrorCode::NotFound,
            format!("plan {plan_id} not found")
        ));
    }
    let plan = load_plan_file(&path)?;
    if plan.plan_id != plan_id {
        bail!(coded(
            ErrorCode::InvalidInput,
            format!(
                "plan file name {} does not match plan id {}",
                plan_id, plan.plan_id
            )
        ));
    }
    if plan.library_id != library.meta().library_id {
        bail!(coded(
            ErrorCode::SourceChanged,
            "plan belongs to a different library"
        ));
    }
    Ok(plan)
}

/// Write a newly sealed plan without replacing an existing plan file.
pub fn store_new_plan(library: &Library, plan: &PlanFile) -> Result<()> {
    plan.validate_shape()?;
    fsutil::create_dir_synced(&library.plans_dir())?;
    let path = library.plan_path(&plan.plan_id)?;
    let bytes = format!("{}\n", serde_json::to_string_pretty(plan)?);
    fsutil::atomic_create_new(&path, bytes.as_bytes())
}

/// Replace an existing plan atomically. Content is fully validated before the call.
pub fn replace_plan(library: &Library, plan: &PlanFile) -> Result<()> {
    plan.validate_shape()?;
    let path = library.plan_path(&plan.plan_id)?;
    if !path.is_file() {
        bail!(coded(
            ErrorCode::NotFound,
            format!("plan {} not found", plan.plan_id)
        ));
    }
    let bytes = format!("{}\n", serde_json::to_string_pretty(plan)?);
    fsutil::atomic_write(&path, bytes.as_bytes())
}

fn validate_dedup_body(body: &DedupPlanBody) -> Result<()> {
    let known = ["exact", "creation", "resized", "similar", "video"];
    if body.kinds.is_empty() || body.kinds.iter().any(|k| !known.contains(&k.as_str())) {
        bail!(coded(
            ErrorCode::InvalidInput,
            "dedup plan has invalid kinds"
        ));
    }
    if body.scan_roots.is_empty() || body.scan_roots.iter().any(|r| r.is_empty()) {
        bail!(coded(
            ErrorCode::InvalidInput,
            "dedup plan needs at least one library-relative scan root"
        ));
    }
    let mut group_ids = HashSet::new();
    let mut keepers = HashSet::new();
    let mut files = 0usize;
    let mut copies = 0usize;
    let mut bytes = 0u64;
    for group in &body.groups {
        if !group_ids.insert(group.group_id.as_str()) {
            bail!(coded(ErrorCode::InvalidInput, "duplicate dedup group id"));
        }
        if !known.contains(&group.kind.as_str()) {
            bail!(coded(
                ErrorCode::InvalidInput,
                "dedup group has invalid kind"
            ));
        }
        if group.review_only == crate::dedup::can_auto_act(&group.kind) {
            bail!(coded(
                ErrorCode::InvalidInput,
                "dedup group review_only does not match kind"
            ));
        }
        validate_dedup_ref(&group.keeper)?;
        if !keepers.insert(group.keeper.path.clone()) {
            bail!(coded(
                ErrorCode::InvalidInput,
                "same keeper path appears in more than one dedup group"
            ));
        }
        if group.copies.is_empty() {
            bail!(coded(ErrorCode::InvalidInput, "dedup group has no copies"));
        }
        let mut paths = HashSet::new();
        for copy in &group.copies {
            validate_dedup_ref(copy)?;
            if copy.path == group.keeper.path {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    "dedup keeper also appears as copy"
                ));
            }
            if !paths.insert(copy.path.folded()) {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    "dedup group has duplicate copy path"
                ));
            }
            if group.kind == "exact" && copy.hash != group.keeper.hash {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    "exact dedup copy hash differs from keeper"
                ));
            }
            if crate::dedup::can_auto_act(&group.kind) {
                copies += 1;
                bytes = bytes.saturating_add(copy.size);
            }
        }
        files += 1 + group.copies.len();
    }
    if body.files_in_groups != files || body.copies != copies || body.bytes_reclaimable != bytes {
        bail!(coded(
            ErrorCode::InvalidInput,
            "dedup plan counts do not match groups"
        ));
    }
    Ok(())
}

fn validate_dedup_ref(file: &DedupFileRef) -> Result<()> {
    if file.hash.is_empty() || !file.hash.starts_with("blake3:") {
        bail!(coded(
            ErrorCode::InvalidInput,
            "dedup file needs content hash"
        ));
    }
    if is_protected_path(&file.path) {
        bail!(coded(
            ErrorCode::InvalidInput,
            "dedup file is in a protected path"
        ));
    }
    Ok(())
}

fn validate_clean_body(body: &CleanPlanBody) -> Result<()> {
    if body.dedup_plan_id.is_empty()
        || body.dedup_plan_digest.is_empty()
        || body.review_digest.is_empty()
    {
        bail!(coded(
            ErrorCode::InvalidInput,
            "clean plan is missing references"
        ));
    }
    let mut keeper_set = HashSet::new();
    for k in &body.keepers {
        if !keeper_set.insert(k.clone()) {
            bail!(coded(ErrorCode::InvalidInput, "duplicate clean keeper"));
        }
        if is_protected_path(k) {
            bail!(coded(ErrorCode::InvalidInput, "clean keeper is protected"));
        }
    }
    if keeper_set.is_empty() && !body.items.is_empty() {
        bail!(coded(
            ErrorCode::InvalidInput,
            "clean items need at least one keeper"
        ));
    }
    let mut item_ids = HashSet::new();
    let mut sources = HashSet::new();
    let mut destinations = HashSet::new();
    let mut trash_ids = HashSet::new();
    let mut bytes = 0u64;
    for item in &body.items {
        if !item_ids.insert(item.item_id.as_str()) {
            bail!(coded(ErrorCode::InvalidInput, "duplicate clean item id"));
        }
        if !sources.insert(item.source.folded()) {
            bail!(coded(ErrorCode::InvalidInput, "duplicate clean source"));
        }
        if !destinations.insert(item.trash_path.folded()) {
            bail!(coded(
                ErrorCode::InvalidInput,
                "duplicate trash destination"
            ));
        }
        if !trash_ids.insert(item.trash_id.as_str()) {
            bail!(coded(ErrorCode::InvalidInput, "duplicate trash id"));
        }
        if !keeper_set.contains(&item.keeper) {
            bail!(coded(
                ErrorCode::InvalidInput,
                "clean item keeper is not in the keeper set"
            ));
        }
        if item.source == item.keeper || keeper_set.contains(&item.source) {
            bail!(coded(
                ErrorCode::InvalidInput,
                "clean item names a keeper as the removable copy"
            ));
        }
        if is_protected_path(&item.source) || is_protected_path(&item.keeper) {
            bail!(coded(
                ErrorCode::InvalidInput,
                "clean item references a protected path"
            ));
        }
        validate_trash_id(&item.trash_id)?;
        let prefix = format!("Sift/Trash/{}/", item.trash_id);
        if !item.trash_path.as_str().starts_with(&prefix)
            || item.trash_path.as_str().split('/').count() != 4
        {
            bail!(coded(
                ErrorCode::InvalidInput,
                "clean trash path does not match trash id"
            ));
        }
        if item.content_hash.is_empty() || item.keeper_hash.is_empty() {
            bail!(coded(ErrorCode::InvalidInput, "clean item missing hashes"));
        }
        if item.group_kind == "exact" && item.content_hash != item.keeper_hash {
            bail!(coded(
                ErrorCode::InvalidInput,
                "exact clean copy hash differs from keeper"
            ));
        }
        bytes = bytes.saturating_add(item.size);
    }
    if body.count != body.items.len() || body.bytes != bytes {
        bail!(coded(
            ErrorCode::InvalidInput,
            "clean plan counts do not match items"
        ));
    }
    Ok(())
}

fn validate_restore_body(body: &RestorePlanBody) -> Result<()> {
    if body.items.is_empty() {
        bail!(coded(ErrorCode::InvalidInput, "restore plan has no items"));
    }
    let mut item_ids = HashSet::new();
    let mut originals = HashSet::new();
    let mut trash_paths = HashSet::new();
    for item in &body.items {
        if !item_ids.insert(item.item_id.as_str()) {
            bail!(coded(ErrorCode::InvalidInput, "duplicate restore item id"));
        }
        if !originals.insert(item.original.folded()) {
            bail!(coded(
                ErrorCode::InvalidInput,
                "duplicate restore original path"
            ));
        }
        if !trash_paths.insert(item.trash_path.folded()) {
            bail!(coded(
                ErrorCode::InvalidInput,
                "duplicate restore trash path"
            ));
        }
        if is_protected_path(&item.original) {
            bail!(coded(
                ErrorCode::InvalidInput,
                "restore destination is a protected path"
            ));
        }
        validate_trash_id(&item.trash_id)?;
        let prefix = format!("Sift/Trash/{}/", item.trash_id);
        if !item.trash_path.as_str().starts_with(&prefix)
            || item.trash_path.as_str().split('/').count() != 4
        {
            bail!(coded(
                ErrorCode::InvalidInput,
                "restore trash path does not match trash id"
            ));
        }
        if item.content_hash.is_empty() {
            bail!(coded(ErrorCode::InvalidInput, "restore item missing hash"));
        }
        if !matches!(item.action, PlanAction::Move | PlanAction::Blocked) {
            bail!(coded(
                ErrorCode::InvalidInput,
                "restore item has invalid action"
            ));
        }
    }
    Ok(())
}

fn validate_trash_id(id: &str) -> Result<()> {
    if !id.starts_with("tr-")
        || id.len() < 4
        || id.len() > 80
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        bail!(coded(
            ErrorCode::InvalidInput,
            format!("invalid trash id: {id}")
        ));
    }
    Ok(())
}

fn is_protected_path(path: &RelPath) -> bool {
    crate::paths::is_protected(path)
}

pub fn item_id(library_id: &str, source: &RelPath, content_hash: &str) -> String {
    deterministic_id("sift.item.v1", &[library_id, source.as_str(), content_hash])
}

pub fn group_id(library_id: &str, mode: PlanMode, destination: &RelPath, label: &str) -> String {
    deterministic_id(
        "sift.group.v1",
        &[library_id, mode.as_str(), destination.as_str(), label],
    )
}

fn deterministic_id(domain: &str, fields: &[&str]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain.as_bytes());
    for field in fields {
        hasher.update(b"\0");
        hasher.update(field.as_bytes());
    }
    let hex = hasher.finalize().to_hex();
    format!(
        "{}-{}",
        if domain.contains("group") { "g" } else { "i" },
        &hex[..32]
    )
}

pub fn sorted_items(items: &mut [PlanItem]) {
    items.sort_by(|a, b| {
        a.source
            .as_str()
            .cmp(b.source.as_str())
            .then_with(|| a.destination.as_str().cmp(b.destination.as_str()))
            .then_with(|| a.content_hash.cmp(&b.content_hash))
            .then_with(|| a.item_id.cmp(&b.item_id))
    });
}

pub fn sorted_groups(groups: &mut [PlanGroup]) {
    groups.sort_by(|a, b| {
        a.destination
            .as_str()
            .cmp(b.destination.as_str())
            .then_with(|| a.label.cmp(&b.label))
            .then_with(|| a.group_id.cmp(&b.group_id))
    });
}
