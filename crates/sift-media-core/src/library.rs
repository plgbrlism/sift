use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::error::{ErrorCode, coded};
use crate::fsutil;
use crate::lock::{DataDirLock, LibraryLock};
use crate::paths::RelPath;

pub const LIBRARY_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LibraryDefaults {
    pub date_scheme: String,
    pub layout: String,
    pub include_subfolders: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct OneByOneSlot {
    pub name: String,
    pub path: String,
    pub scope: crate::plan::PathScope,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LibraryMeta {
    pub schema_version: u32,
    pub library_id: String,
    pub name: String,
    pub time_zone: String,
    pub created_at: String,
    pub updated_at: String,
    pub managed_tree: String,
    pub state_dir: String,
    pub defaults: LibraryDefaults,
    pub one_by_one_slots: Vec<OneByOneSlot>,
}

pub fn now_rfc3339() -> Result<String> {
    Ok(OffsetDateTime::now_utc().format(&Rfc3339)?)
}

pub fn validate_time_zone(zone: &str) -> Result<()> {
    if zone.is_empty() || zone.starts_with('/') || zone.contains("..") {
        bail!(coded(
            ErrorCode::InvalidInput,
            format!("invalid IANA time zone: {zone}")
        ));
    }
    jiff::tz::TimeZone::get(zone).map_err(|_| {
        coded(
            ErrorCode::InvalidInput,
            format!("invalid IANA time zone: {zone}"),
        )
    })?;
    Ok(())
}

pub struct Library {
    root: PathBuf,
    state: PathBuf,
    meta: LibraryMeta,
    _lock: Option<LibraryLock>,
}

impl Library {
    pub fn init(root: &Path, name: Option<&str>, time_zone: &str) -> Result<LibraryMeta> {
        validate_time_zone(time_zone)?;
        if !root.exists() {
            fs::create_dir_all(root).with_context(|| format!("create {}", root.display()))?;
        }
        if !root.is_dir() {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!("library root is not a directory: {}", root.display())
            ));
        }
        let root = root
            .canonicalize()
            .unwrap_or_else(|_| fsutil::resolve_existing(root));
        let managed = root.join("Sift");
        let state = managed.join(".sift");
        if managed.exists() {
            if state.join("library.json").is_file() {
                return Err(coded(
                    ErrorCode::Conflict,
                    format!("library is already initialized at {}", root.display()),
                ));
            }
            return Err(coded(
                ErrorCode::Conflict,
                format!(
                    "managed folder {} exists without a 1.0 library marker; rename it or choose another library root",
                    managed.display()
                ),
            ));
        }
        fs::create_dir(&managed).with_context(|| format!("create {}", managed.display()))?;
        fsutil::create_dir_synced(&state)?;
        let _lock = LibraryLock::acquire(&state.join("lock"))?;
        if state.join("library.json").exists() {
            return Err(coded(
                ErrorCode::Conflict,
                format!("library is already initialized at {}", root.display()),
            ));
        }
        let now = now_rfc3339()?;
        let default_name = root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Library")
            .to_string();
        let meta = LibraryMeta {
            schema_version: LIBRARY_SCHEMA_VERSION,
            library_id: Uuid::new_v4().simple().to_string(),
            name: name.unwrap_or(&default_name).to_string(),
            time_zone: time_zone.to_string(),
            created_at: now.clone(),
            updated_at: now,
            managed_tree: "Sift".to_string(),
            state_dir: "Sift/.sift".to_string(),
            defaults: LibraryDefaults {
                date_scheme: "week".to_string(),
                layout: "flat".to_string(),
                include_subfolders: true,
            },
            one_by_one_slots: Vec::new(),
        };
        let json = format!("{}\n", serde_json::to_string_pretty(&meta)?);
        fsutil::atomic_create_new(&state.join("library.json"), json.as_bytes())?;
        fsutil::atomic_create_new(&state.join("revision"), b"0\n")?;
        Ok(meta)
    }

    pub fn open(root: &Path) -> Result<Self> {
        if !root.is_dir() {
            bail!(coded(
                ErrorCode::NotFound,
                format!("library root not found: {}", root.display())
            ));
        }
        let root = root
            .canonicalize()
            .unwrap_or_else(|_| fsutil::resolve_existing(root));
        for rel in ["Sift", "Sift/.sift"] {
            crate::paths::ensure_no_symlink(&root, &RelPath::parse(rel)?)?;
        }
        let state = root.join("Sift").join(".sift");
        let meta_path = state.join("library.json");
        if !meta_path.is_file() {
            bail!(coded(
                ErrorCode::NotFound,
                format!(
                    "not a 1.0 library: {} has no Sift/.sift/library.json; run `sift library init {}` on an unowned folder",
                    root.display(),
                    root.display()
                )
            ));
        }
        let text = fs::read_to_string(&meta_path)
            .with_context(|| format!("read {}", meta_path.display()))?;
        let raw: serde_json::Value = serde_json::from_str(&text)
            .with_context(|| format!("parse {}", meta_path.display()))?;
        let version = raw
            .get("schema_version")
            .and_then(serde_json::Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| {
                coded(
                    ErrorCode::InvalidInput,
                    "library.json has no valid schema_version",
                )
            })?;
        if version > LIBRARY_SCHEMA_VERSION {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!(
                    "library state schema {version} is newer than this sift ({}); update sift; state is read-only",
                    LIBRARY_SCHEMA_VERSION
                )
            ));
        }
        let meta: LibraryMeta = serde_json::from_value(raw)
            .with_context(|| format!("parse {}", meta_path.display()))?;
        if meta.schema_version != LIBRARY_SCHEMA_VERSION {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!("unsupported library state schema {}", meta.schema_version)
            ));
        }
        if meta.managed_tree != "Sift" || meta.state_dir != "Sift/.sift" {
            bail!(coded(
                ErrorCode::InvalidInput,
                "library state path fields are invalid"
            ));
        }
        for rel in [
            "Sift",
            "Sift/.sift",
            "Sift/.sift/library.json",
            "Sift/.sift/revision",
            "Sift/.sift/plans",
            "Sift/.sift/journal",
            "Sift/.sift/review",
            "Sift/.sift/trash",
            "Sift/Trash",
        ] {
            crate::paths::ensure_no_symlink(&root, &RelPath::parse(rel)?)?;
        }
        Ok(Self {
            root,
            state,
            meta,
            _lock: None,
        })
    }

    pub fn open_for_write(root: &Path) -> Result<Self> {
        let mut lib = Self::open(root)?;
        let lock = LibraryLock::acquire(&lib.state.join("lock"))?;
        lib._lock = Some(lock);
        lib.reconcile_interrupted()?;
        Ok(lib)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn state_dir(&self) -> &Path {
        &self.state
    }

    pub fn meta(&self) -> &LibraryMeta {
        &self.meta
    }

    pub fn plans_dir(&self) -> PathBuf {
        self.state.join("plans")
    }

    pub fn journal_dir(&self) -> PathBuf {
        self.state.join("journal")
    }

    pub fn review_dir(&self) -> PathBuf {
        self.state.join("review")
    }

    pub fn trash_sidecar_dir(&self) -> PathBuf {
        self.state.join("trash")
    }

    pub fn review_path(&self, dedup_digest: &str) -> Result<PathBuf> {
        let hex = dedup_digest
            .strip_prefix("blake3:")
            .ok_or_else(|| coded(ErrorCode::InvalidInput, "review key is not a blake3 digest"))?;
        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            bail!(coded(
                ErrorCode::InvalidInput,
                "review key has an invalid blake3 digest"
            ));
        }
        Ok(self.review_dir().join(format!("{hex}.json")))
    }

    pub fn plan_path(&self, plan_id: &str) -> Result<PathBuf> {
        validate_plan_id(plan_id)?;
        Ok(self.plans_dir().join(format!("{plan_id}.json")))
    }

    pub fn read_revision(&self) -> Result<u64> {
        let path = self.state.join("revision");
        let text = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
        text.trim().parse::<u64>().map_err(|_| {
            coded(
                ErrorCode::InvalidInput,
                format!("invalid library revision in {}", path.display()),
            )
        })
    }

    pub fn write_revision(&self, revision: u64) -> Result<()> {
        fsutil::atomic_write(
            &self.state.join("revision"),
            format!("{revision}\n").as_bytes(),
        )
    }

    pub fn update_time_zone(&mut self, zone: &str) -> Result<()> {
        validate_time_zone(zone)?;
        self.meta.time_zone = zone.to_string();
        self.save_meta()
    }

    fn save_meta(&mut self) -> Result<()> {
        self.meta.updated_at = now_rfc3339()?;
        let json = format!("{}\n", serde_json::to_string_pretty(&self.meta)?);
        fsutil::atomic_write(&self.state.join("library.json"), json.as_bytes())
    }

    pub fn add_one_by_one_slot(&mut self, name: &str, path: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() || name.len() > 60 || name.contains('/') || name.contains('\\') {
            bail!(coded(
                ErrorCode::InvalidInput,
                "invalid One by one target name"
            ));
        }
        if self.meta.one_by_one_slots.iter().any(|s| s.name == name) {
            bail!(coded(
                ErrorCode::InvalidInput,
                format!("target already exists: {name}")
            ));
        }
        if self.meta.one_by_one_slots.len() >= 10 {
            bail!(coded(
                ErrorCode::InvalidInput,
                "One by one allows at most 10 targets"
            ));
        }
        let raw = path.trim();
        if raw.is_empty() {
            bail!(coded(ErrorCode::InvalidInput, "target path is required"));
        }
        let path_buf = PathBuf::from(raw);
        let scope = if path_buf.is_absolute() {
            if !path_buf.is_dir() {
                bail!(coded(
                    ErrorCode::NotFound,
                    "external target folder is missing"
                ));
            }
            crate::plan::PathScope::External
        } else {
            let rel = crate::paths::RelPath::parse(raw)?;
            if crate::paths::is_protected(&rel) {
                bail!(coded(ErrorCode::InvalidInput, "target folder is protected"));
            }
            crate::plan::PathScope::Library
        };
        self.meta.one_by_one_slots.push(OneByOneSlot {
            name: name.to_string(),
            path: raw.to_string(),
            scope,
        });
        self.save_meta()
    }

    pub fn remove_one_by_one_slot(&mut self, name: &str) -> Result<()> {
        let before = self.meta.one_by_one_slots.len();
        self.meta.one_by_one_slots.retain(|s| s.name != name);
        if self.meta.one_by_one_slots.len() == before {
            bail!(coded(
                ErrorCode::NotFound,
                format!("target not found: {name}")
            ));
        }
        self.save_meta()
    }

    pub fn to_absolute(&self, rel: &RelPath) -> PathBuf {
        rel.to_path(&self.root)
    }

    pub fn from_absolute(&self, path: &Path) -> Result<RelPath> {
        crate::paths::relative_to(&self.root, path)
    }

    fn reconcile_interrupted(&self) -> Result<()> {
        crate::trash_flow::reconcile(self)?;
        crate::plan_apply::reconcile(self)
    }
}

#[derive(Debug, Serialize)]
pub struct LibraryInspection {
    pub root: String,
    pub schema_version: u32,
    pub supported_schema_version: u32,
    pub read_only: bool,
    pub update_required: bool,
    pub library: serde_json::Value,
    pub revision: Option<u64>,
    pub message: Option<String>,
}

/// Inspect a library without modifying state. Newer schema versions remain
/// readable here but every mutating command refuses through `Library::open`.
pub fn inspect_library(root: &Path) -> Result<LibraryInspection> {
    if !root.is_dir() {
        bail!(coded(
            ErrorCode::NotFound,
            format!("library root not found: {}", root.display())
        ));
    }
    let root = root
        .canonicalize()
        .unwrap_or_else(|_| fsutil::resolve_existing(root));
    for rel in ["Sift", "Sift/.sift", "Sift/.sift/library.json"] {
        crate::paths::ensure_no_symlink(&root, &RelPath::parse(rel)?)?;
    }
    let state = root.join("Sift").join(".sift");
    let meta_path = state.join("library.json");
    if !meta_path.is_file() {
        bail!(coded(
            ErrorCode::NotFound,
            format!(
                "not a 1.0 library: {} has no Sift/.sift/library.json; run `sift library init {}` on an unowned folder",
                root.display(),
                root.display()
            )
        ));
    }
    let text =
        fs::read_to_string(&meta_path).with_context(|| format!("read {}", meta_path.display()))?;
    let value: serde_json::Value =
        serde_json::from_str(&text).with_context(|| format!("parse {}", meta_path.display()))?;
    let schema_version = value
        .get("schema_version")
        .and_then(serde_json::Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| {
            coded(
                ErrorCode::InvalidInput,
                "library.json has no valid schema_version",
            )
        })?;
    if schema_version > LIBRARY_SCHEMA_VERSION {
        let revision = fs::read_to_string(state.join("revision"))
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok());
        return Ok(LibraryInspection {
            root: root.display().to_string(),
            schema_version,
            supported_schema_version: LIBRARY_SCHEMA_VERSION,
            read_only: true,
            update_required: true,
            library: value,
            revision,
            message: Some(format!(
                "library state schema {schema_version} is newer than this sift ({}); update sift; state is read-only",
                LIBRARY_SCHEMA_VERSION
            )),
        });
    }
    let library = Library::open(&root)?;
    Ok(LibraryInspection {
        root: root.display().to_string(),
        schema_version,
        supported_schema_version: LIBRARY_SCHEMA_VERSION,
        read_only: false,
        update_required: false,
        library: serde_json::to_value(library.meta())?,
        revision: Some(library.read_revision()?),
        message: None,
    })
}

pub fn validate_plan_id(plan_id: &str) -> Result<()> {
    let valid = plan_id.starts_with("p-")
        && plan_id.len() >= 4
        && plan_id.len() <= 80
        && plan_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if !valid {
        bail!(coded(
            ErrorCode::InvalidInput,
            format!("invalid plan id: {plan_id}")
        ));
    }
    Ok(())
}

/// Used only by the legacy modules during migration; never opens old state.
#[allow(dead_code)]
pub fn acquire_data_dir_lock(dir: &Path) -> Result<DataDirLock> {
    DataDirLock::acquire(dir)
}
