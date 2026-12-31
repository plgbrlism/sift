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
    Undo,
}

impl PlanKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sort => "sort",
            Self::Dedup => "dedup",
            Self::Clean => "clean",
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
    pub groups: Vec<PlanGroup>,
    pub items: Vec<PlanItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<PlanIssue>,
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
    groups: &'a [PlanGroup],
    items: &'a [PlanItem],
    #[serde(skip_serializing_if = "slice_is_empty")]
    issues: &'a [PlanIssue],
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
                groups: &self.groups,
                items: &self.items,
                issues: &self.issues,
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
            groups,
            items,
            issues: Vec::new(),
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
            groups: Vec::new(),
            items,
            issues: Vec::new(),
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
                if self.undo_of.is_some() {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "sort plans cannot name an undo target"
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
            PlanKind::Undo => {
                if self.mode.is_some() || self.options.is_some() {
                    bail!(coded(
                        ErrorCode::InvalidInput,
                        "undo plans cannot have mode or options"
                    ));
                }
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
            PlanKind::Dedup | PlanKind::Clean => {
                bail!(coded(
                    ErrorCode::InvalidInput,
                    format!("plan kind {:?} is not supported yet", self.kind)
                ));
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
