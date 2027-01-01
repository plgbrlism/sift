use crate::session::{self, Job, SessionInfo};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sift_media_core::duplicate;
use sift_media_core::error::{ErrorCode, coded, error_code};
use sift_media_core::history;
use sift_media_core::library::Library;
use sift_media_core::library_scan::scan_library_with_progress;
use sift_media_core::modes::create_plan_for_mode_name_with_progress;
use sift_media_core::paths::RelPath;
use sift_media_core::plan::{
    FileDateSource, Granularity, Layout, PlanAction, PlanFile, PlanStatus, load_stored_plan,
    load_stored_plan_shared, replace_plan, store_new_plan,
};
use sift_media_core::plan_apply::apply_plan_with_progress;
use sift_media_core::plan_edit::{EditRequest, edit_plan, preview_edit};
use sift_media_core::portable_trash;
use sift_media_core::progress::Progress;
use sift_media_core::review::DecisionState;
use sift_media_core::trash_flow;
use sift_media_core::undo_plan::{mark_operation_undone, prepare_undo};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_REQUEST_BYTES: usize = 64 * 1024;
pub const MAX_PATH_BYTES: usize = 4096;
pub const MAX_REQUEST_ID_BYTES: usize = 128;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub version: u32,
    pub op: String,
    #[serde(default)]
    pub request_id: Option<String>,
    pub payload: Value,
}

#[derive(Debug, Serialize, Clone)]
pub struct BridgeError {
    pub code: String,
    pub stage: String,
    pub message: String,
    pub retryable: bool,
    pub hint: String,
}

#[derive(Debug, Serialize)]
pub struct Response {
    pub version: u32,
    pub ok: bool,
    pub request_id: Option<String>,
    pub result: Option<Value>,
    pub error: Option<BridgeError>,
    pub warnings: Vec<String>,
}

impl Response {
    pub fn ok(request_id: Option<String>, result: Value) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            ok: true,
            request_id,
            result: Some(result),
            error: None,
            warnings: Vec::new(),
        }
    }

    pub fn error(
        request_id: Option<String>,
        code: ErrorCode,
        stage: &str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            ok: false,
            request_id,
            result: None,
            error: Some(BridgeError {
                code: code.as_str().to_string(),
                stage: stage.to_string(),
                message: message.into(),
                retryable: code.retryable(),
                hint: code.hint().to_string(),
            }),
            warnings: Vec::new(),
        }
    }

    pub fn from_anyhow(request_id: Option<String>, stage: &str, err: &anyhow::Error) -> Self {
        Self::error(request_id, error_code(err), stage, format!("{err:#}"))
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| internal_panic_json())
    }
}

pub fn internal_panic_json() -> String {
    Response::error(
        None,
        ErrorCode::Internal,
        "jni",
        "native panic caught at the FFI boundary",
    )
    .to_json()
}

pub fn null_request_json() -> String {
    Response::error(None, ErrorCode::InvalidInput, "jni", "null request string").to_json()
}

pub fn hello() -> String {
    Response::ok(
        None,
        json!({
            "protocol_version": PROTOCOL_VERSION,
            "core_version": env!("CARGO_PKG_VERSION"),
            "target": env!("SIFT_TARGET"),
            "features": [
                "library.open", "library.init", "library.scan", "library.reconcile",
                "plan.create", "plan.summary", "plan.groups", "plan.items",
                "plan.preview.edit", "plan.edit", "plan.discard", "plan.apply",
                "history.list", "history.detail", "undo.prepare", "undo.apply",
                "duplicate.plan", "duplicate.groups", "duplicate.decide",
                "duplicate.clean.create", "trash.list", "trash.preview",
                "trash.empty", "trash.restore.plan", "library.empty_dirs.preview", "library.empty_dirs.clean", "job.status", "job.cancel"
            ],
        }),
    )
    .to_json()
}

fn validate_string(value: &str, max: usize, name: &str) -> Result<()> {
    if value.len() > max || value.contains('\0') {
        bail!(coded(
            ErrorCode::InvalidInput,
            format!("{name} is too long or contains NUL")
        ));
    }
    Ok(())
}

pub fn parse_request(input: &str) -> std::result::Result<Request, Box<Response>> {
    if input.len() > MAX_REQUEST_BYTES {
        return Err(Box::new(Response::error(
            None,
            ErrorCode::InvalidInput,
            "protocol.size",
            "request exceeds the 64 KiB limit",
        )));
    }
    let request: Request = serde_json::from_str(input).map_err(|e| {
        Box::new(Response::error(
            None,
            ErrorCode::InvalidInput,
            "protocol.parse",
            format!("malformed request JSON: {e}"),
        ))
    })?;
    if request.version != PROTOCOL_VERSION {
        return Err(Box::new(Response::error(
            request.request_id.clone(),
            ErrorCode::InvalidInput,
            "protocol.version",
            format!(
                "unsupported protocol version {}; expected {}",
                request.version, PROTOCOL_VERSION
            ),
        )));
    }
    if let Some(id) = &request.request_id
        && (id.len() > MAX_REQUEST_ID_BYTES || id.contains('\0'))
    {
        return Err(Box::new(Response::error(
            request.request_id,
            ErrorCode::InvalidInput,
            "protocol.request_id",
            "request_id is too long or contains NUL",
        )));
    }
    Ok(request)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OpenPayload {
    root: String,
    cache_dir: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    time_zone: Option<String>,
}

fn library_summary(library: &Library, path: &Path) -> Result<Value> {
    let meta = library.meta();
    Ok(json!({
        "library_id": meta.library_id,
        "name": meta.name,
        "time_zone": meta.time_zone,
        "state_version": meta.schema_version,
        "revision": library.read_revision()?,
        "root": path.display().to_string(),
        "defaults": meta.defaults,
    }))
}

pub fn open(request_json: &str) -> String {
    let request = match parse_request(request_json) {
        Ok(request) => request,
        Err(response) => return response.to_json(),
    };
    let stage = request.op.as_str();
    match request.op.as_str() {
        "library.open" | "library.init" => {}
        _ => {
            return Response::error(
                request.request_id,
                ErrorCode::InvalidInput,
                "protocol.op",
                "nativeOpen accepts library.open and library.init",
            )
            .to_json();
        }
    }
    let payload: OpenPayload = match serde_json::from_value(request.payload) {
        Ok(payload) => payload,
        Err(e) => {
            return Response::error(
                request.request_id,
                ErrorCode::InvalidInput,
                stage,
                format!("invalid open payload: {e}"),
            )
            .to_json();
        }
    };
    if let Err(err) = validate_string(&payload.root, MAX_PATH_BYTES, "root") {
        return Response::from_anyhow(request.request_id, stage, &err).to_json();
    }
    if let Err(err) = validate_string(&payload.cache_dir, MAX_PATH_BYTES, "cache_dir") {
        return Response::from_anyhow(request.request_id, stage, &err).to_json();
    }
    let root = PathBuf::from(&payload.root);
    let cache_dir = PathBuf::from(&payload.cache_dir);
    if request.op == "library.init" {
        let zone = payload.time_zone.as_deref().unwrap_or("UTC");
        if let Err(err) = Library::init(&root, payload.name.as_deref(), zone) {
            return Response::from_anyhow(request.request_id, stage, &err).to_json();
        }
    }
    let library = match Library::open(&root) {
        Ok(library) => library,
        Err(err) => return Response::from_anyhow(request.request_id, stage, &err).to_json(),
    };
    let mut result = match library_summary(&library, &root) {
        Ok(value) => value,
        Err(err) => return Response::from_anyhow(request.request_id, stage, &err).to_json(),
    };
    let handle = match session::register(library.root(), &cache_dir) {
        Ok(handle) => handle,
        Err(err) => return Response::from_anyhow(request.request_id, stage, &err).to_json(),
    };
    result["handle"] = json!(handle);
    Response::ok(request.request_id, result).to_json()
}

fn trash_cache() -> &'static Mutex<HashMap<String, (String, Value)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (String, Value)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn trash_cache_stamp(library: &Library) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    library.read_revision().unwrap_or(0).hash(&mut hasher);
    for name in ["entries.jsonl", "operations.jsonl"] {
        if let Ok(meta) = std::fs::metadata(library.journal_dir().join(name)) {
            meta.len().hash(&mut hasher);
            meta.modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0)
                .hash(&mut hasher);
        }
    }
    let mut entries: Vec<(String, u64, u128)> = Vec::new();
    if let Ok(dir) = std::fs::read_dir(library.trash_sidecar_dir()) {
        for entry in dir.flatten() {
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            entries.push((
                entry.file_name().to_string_lossy().into_owned(),
                meta.len(),
                mtime,
            ));
        }
    }
    entries.sort();
    for entry in entries {
        entry.hash(&mut hasher);
    }
    format!("{:016x}", hasher.finish())
}

fn cached_trash_list(library: &Library) -> Result<Value> {
    let key = library.root().to_string_lossy().into_owned();
    let stamp = trash_cache_stamp(library);
    if let Ok(cache) = trash_cache().lock()
        && let Some((cached_stamp, value)) = cache.get(&key)
        && *cached_stamp == stamp
    {
        return Ok(value.clone());
    }
    let items = portable_trash::active_sidecars(library)?;
    let value = json!({ "items": items });
    if let Ok(mut cache) = trash_cache().lock() {
        cache.insert(key, (stamp, value.clone()));
    }
    Ok(value)
}

fn empty_dirs_cache_path(library: &Library) -> PathBuf {
    library.state_dir().join("empty-dirs-cache.json")
}

fn preview_empty_dirs_cached(library: &Library) -> Result<Value> {
    let revision = library.read_revision()?;
    let journal_stamp = std::fs::metadata(library.journal_dir().join("entries.jsonl"))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let stamp = format!("{revision}:{journal_stamp}");
    let path = empty_dirs_cache_path(library);
    if let Ok(text) = std::fs::read_to_string(&path)
        && let Ok(value) = serde_json::from_str::<Value>(&text)
        && value.get("stamp").and_then(Value::as_str) == Some(stamp.as_str())
        && let Some(report) = value.get("report")
    {
        return Ok(report.clone());
    }
    let report = sift_media_core::empty_dirs::preview_empty_dirs(library.root())?;
    let report_value = serde_json::to_value(&report)?;
    let cache = json!({ "stamp": stamp, "report": report_value });
    let _ = std::fs::write(
        &path,
        format!("{}\n", serde_json::to_string_pretty(&cache)?),
    );
    Ok(report_value)
}

fn invalidate_empty_dirs_cache(library: &Library) {
    let _ = std::fs::remove_file(empty_dirs_cache_path(library));
}

fn plan_summary(library: &Library, plan: &PlanFile) -> Result<Value> {
    let revision = library.read_revision()?;
    let count = |action: PlanAction| plan.items.iter().filter(|i| i.action == action).count();
    let stale = plan.status == PlanStatus::Sealed && plan.base_revision != revision;
    let cleanup_active = plan.exact_cleanup_active();
    let clean = clean_summary(plan, cleanup_active);
    let restored = plan
        .restore
        .as_ref()
        .map(|body| {
            body.items
                .iter()
                .filter(|item| item.action == PlanAction::Move)
                .count()
        })
        .unwrap_or(0);
    let user_excluded = plan
        .items
        .iter()
        .filter(|item| {
            item.action == PlanAction::Exclude
                && !(cleanup_active && item.reason == "duplicate.cleanup")
        })
        .count();
    Ok(json!({
        "plan_id": plan.plan_id,
        "kind": plan.kind,
        "mode": plan.mode.map(|m| m.as_str()),
        "digest": plan.digest,
        "status": plan.status,
        "created_at": plan.created_at,
        "library_id": plan.library_id,
        "library_name": library.meta().name,
        "library_time_zone": library.meta().time_zone,
        "base_revision": plan.base_revision,
        "revision": revision,
        "stale": stale,
        "groups": plan.groups.len(),
        "items": plan.items.len(),
        "moves": count(PlanAction::Move),
        "restored": restored,
        "skips": count(PlanAction::Skip),
        "excluded": user_excluded,
        "in_place": count(PlanAction::InPlace),
        "blocked": count(PlanAction::Blocked),
        "duplicates": clean,
        "warnings": plan.warnings,
    }))
}

fn clean_summary(plan: &PlanFile, active: bool) -> Value {
    let Some(clean) = plan.clean.as_ref() else {
        return Value::Null;
    };
    if !active {
        return json!({
            "active": false,
            "groups": 0,
            "copies": 0,
            "bytes": 0,
        });
    }
    let groups = clean
        .items
        .iter()
        .map(|item| item.group_id.as_str())
        .collect::<std::collections::HashSet<_>>()
        .len();
    json!({
        "active": true,
        "groups": groups,
        "copies": clean.items.len(),
        "bytes": clean.bytes,
    })
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct EditPayload {
    #[serde(default)]
    exclude: Vec<String>,
    #[serde(default)]
    include: Vec<String>,
    #[serde(default)]
    skip_groups: Vec<String>,
    #[serde(default)]
    unskip_groups: Vec<String>,
    #[serde(default)]
    rename_groups: Vec<(String, String)>,
    #[serde(default)]
    remove_exact_duplicates: Option<bool>,
}

impl From<EditPayload> for EditRequest {
    fn from(value: EditPayload) -> Self {
        Self {
            exclude: value.exclude,
            include: value.include,
            skip_groups: value.skip_groups,
            unskip_groups: value.unskip_groups,
            rename_groups: value.rename_groups,
            remove_exact_duplicates: value.remove_exact_duplicates,
        }
    }
}

fn cursor_limit(payload: &Value, default_limit: usize) -> Result<(usize, usize)> {
    let cursor = payload.get("cursor").and_then(Value::as_u64).unwrap_or(0) as usize;
    let limit = payload
        .get("limit")
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .unwrap_or(default_limit)
        .min(500);
    if cursor > MAX_REQUEST_BYTES * 1000 {
        bail!(coded(ErrorCode::InvalidInput, "cursor out of range"));
    }
    Ok((cursor, limit))
}

pub fn call(handle: u64, request_json: &str) -> String {
    let request = match parse_request(request_json) {
        Ok(request) => request,
        Err(response) => return response.to_json(),
    };
    let stage = request.op.as_str();
    let result = match request.op.as_str() {
        "job.status" => {
            let job_id = match request.payload.get("job_id").and_then(Value::as_str) {
                Some(id) => id,
                None => {
                    return Response::error(
                        request.request_id,
                        ErrorCode::InvalidInput,
                        stage,
                        "job_id is required",
                    )
                    .to_json();
                }
            };
            session::job_status(handle, job_id)
        }
        "job.cancel" => {
            let job_id = match request.payload.get("job_id").and_then(Value::as_str) {
                Some(id) => id,
                None => {
                    return Response::error(
                        request.request_id,
                        ErrorCode::InvalidInput,
                        stage,
                        "job_id is required",
                    )
                    .to_json();
                }
            };
            session::cancel_job(handle, job_id)
        }
        op => {
            let info = match session::session(handle) {
                Ok(info) => info,
                Err(err) => {
                    return Response::from_anyhow(request.request_id, stage, &err).to_json();
                }
            };
            match op {
                "library.reconcile" => {
                    let library = match Library::open_for_write(&info.root) {
                        Ok(library) => library,
                        Err(err) => {
                            return Response::from_anyhow(request.request_id, stage, &err)
                                .to_json();
                        }
                    };
                    library_summary(&library, &info.root)
                }
                "plan.summary" => {
                    let plan_id = request
                        .payload
                        .get("plan_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    Library::open(&info.root).and_then(|library| {
                        let session = load_stored_plan_shared(&library, plan_id)?;
                        plan_summary(&library, session.plan.as_ref())
                    })
                }
                "plan.groups" => {
                    let plan_id = request
                        .payload
                        .get("plan_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let (cursor, limit) = match cursor_limit(&request.payload, 50) {
                        Ok(v) => v,
                        Err(err) => {
                            return Response::from_anyhow(request.request_id, stage, &err)
                                .to_json();
                        }
                    };
                    Library::open(&info.root).and_then(|library| {
                        let session = load_stored_plan_shared(&library, plan_id)?;
                        let plan = &*session.plan;
                        let total = plan.groups.len();
                        let start = cursor.min(total);
                        let end = start.saturating_add(limit).min(total);
                        let groups: Vec<Value> = plan.groups[start..end]
                            .iter()
                            .map(|group| {
                                let items: Vec<_> = session
                                    .group_indices(&group.group_id)
                                    .iter()
                                    .filter_map(|&idx| plan.items.get(idx))
                                    .collect();
                                let size_bytes: u64 = items.iter().map(|item| item.size).sum();
                                let has_attention = items
                                    .iter()
                                    .any(|item| matches!(item.action, PlanAction::Blocked));
                                let active_count = items
                                    .iter()
                                    .filter(|item| {
                                        !(item.action == PlanAction::Exclude
                                            && item.reason == "duplicate.cleanup")
                                    })
                                    .count();
                                json!({
                                    "group_id": group.group_id,
                                    "label": group.label,
                                    "destination": group.destination,
                                    "item_count": active_count,
                                    "size_bytes": size_bytes,
                                    "editable": group.editable,
                                    "mergeable": group.mergeable,
                                    "has_attention": has_attention,
                                })
                            })
                            .collect();
                        Ok(json!({
                            "plan_id": plan.plan_id,
                            "total": total,
                            "cursor": cursor,
                            "next_cursor": (end < total).then_some(end),
                            "groups": groups,
                        }))
                    })
                }
                "plan.items" => {
                    let plan_id = request
                        .payload
                        .get("plan_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let group = request.payload.get("group_id").and_then(Value::as_str);
                    let (cursor, limit) = match cursor_limit(&request.payload, 100) {
                        Ok(v) => v,
                        Err(err) => {
                            return Response::from_anyhow(request.request_id, stage, &err)
                                .to_json();
                        }
                    };
                    Library::open(&info.root).and_then(|library| {
                        let session = load_stored_plan_shared(&library, plan_id)?;
                        let plan = &*session.plan;
                        let items: Vec<Value>;
                        let total: usize;
                        let end: usize;
                        if let Some(group_id) = group {
                            let indices = session.group_indices(group_id);
                            total = indices.len();
                            let start = cursor.min(total);
                            end = start.saturating_add(limit).min(total);
                            items = indices[start..end]
                                .iter()
                                .filter_map(|&idx| plan.items.get(idx))
                                .map(serde_json::to_value)
                                .collect::<std::result::Result<_, _>>()?;
                        } else {
                            total = plan.items.len();
                            let start = cursor.min(total);
                            end = start.saturating_add(limit).min(total);
                            items = plan.items[start..end]
                                .iter()
                                .map(serde_json::to_value)
                                .collect::<std::result::Result<_, _>>()?;
                        }
                        Ok(json!({
                            "plan_id": plan.plan_id,
                            "total": total,
                            "cursor": cursor,
                            "next_cursor": (end < total).then_some(end),
                            "items": items,
                        }))
                    })
                }
                "plan.preview.edit" | "plan.edit" => {
                    let plan_id = request
                        .payload
                        .get("plan_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let edit_value = request.payload.get("edit").cloned().unwrap_or(Value::Null);
                    let edit_payload: EditPayload = match serde_json::from_value(edit_value) {
                        Ok(edit) => edit,
                        Err(e) => {
                            return Response::error(
                                request.request_id,
                                ErrorCode::InvalidInput,
                                stage,
                                format!("invalid edit payload: {e}"),
                            )
                            .to_json();
                        }
                    };
                    let edit: EditRequest = edit_payload.into();
                    let library_result = if op == "plan.preview.edit" {
                        Library::open(&info.root)
                    } else {
                        Library::open_for_write(&info.root)
                    };
                    library_result.and_then(|library| {
                        let plan = if op == "plan.preview.edit" {
                            preview_edit(&library, plan_id, &edit)?
                        } else {
                            edit_plan(&library, plan_id, &edit)?
                        };
                        plan_summary(&library, &plan)
                    })
                }
                "plan.discard" => {
                    let plan_id = request
                        .payload
                        .get("plan_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    Library::open_for_write(&info.root).and_then(|library| {
                        let mut plan = load_stored_plan(&library, plan_id)?;
                        if plan.status != PlanStatus::Sealed {
                            bail!(coded(
                                ErrorCode::Conflict,
                                "only a sealed plan can be discarded"
                            ));
                        }
                        plan.status = PlanStatus::Discarded;
                        replace_plan(&library, &plan)?;
                        plan_summary(&library, &plan)
                    })
                }
                "history.list" => {
                    let (cursor, limit) = match cursor_limit(&request.payload, 50) {
                        Ok(v) => v,
                        Err(err) => {
                            return Response::from_anyhow(request.request_id, stage, &err)
                                .to_json();
                        }
                    };
                    Library::open(&info.root).and_then(|library| {
                        let operations = history::list(&library)?;
                        let total = operations.len();
                        let start = cursor.min(total);
                        let end = start.saturating_add(limit).min(total);
                        Ok(json!({
                            "total": total,
                            "cursor": cursor,
                            "next_cursor": (end < total).then_some(end),
                            "operations": operations[start..end],
                        }))
                    })
                }
                "history.detail" => {
                    let op_id = request
                        .payload
                        .get("operation_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let (cursor, limit) = match cursor_limit(&request.payload, 200) {
                        Ok(v) => v,
                        Err(err) => {
                            return Response::from_anyhow(request.request_id, stage, &err)
                                .to_json();
                        }
                    };
                    Library::open(&info.root).and_then(|library| {
                        let mut detail = history::detail(&library, op_id)?;
                        let total = detail.items.len();
                        let start = cursor.min(total);
                        let end = start.saturating_add(limit).min(total);
                        detail.items = detail.items[start..end].to_vec();
                        Ok(json!({
                            "operation": detail.operation,
                            "items": detail.items,
                            "total_items": total,
                            "next_cursor": (end < total).then_some(end),
                        }))
                    })
                }
                "undo.prepare" => {
                    let op_id = request.payload.get("operation_id").and_then(Value::as_str);
                    Library::open_for_write(&info.root).and_then(|library| {
                        let (original, plan) = prepare_undo(&library, op_id)?;
                        Ok(json!({
                            "undo_of": original,
                            "plan": plan_summary(&library, &plan)?,
                        }))
                    })
                }
                "duplicate.plan" => (|| -> Result<Value> {
                    let kinds: Vec<String> = request
                        .payload
                        .get("kinds")
                        .cloned()
                        .map(serde_json::from_value)
                        .transpose()?
                        .unwrap_or_default();
                    Library::open_for_write(&info.root).and_then(|library| {
                        let plan = duplicate::create_dedup_plan(&library, &info.cache_dir, &kinds)?;
                        plan_summary(&library, &plan)
                    })
                })(),
                "duplicate.groups" => (|| -> Result<Value> {
                    let plan_id = request
                        .payload
                        .get("plan_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let (cursor, limit) = cursor_limit(&request.payload, 20)?;
                    let copies_cursor = request
                        .payload
                        .get("copies_cursor")
                        .and_then(Value::as_u64)
                        .unwrap_or(0) as usize;
                    let copies_limit = request
                        .payload
                        .get("copies_limit")
                        .and_then(Value::as_u64)
                        .unwrap_or(50) as usize;
                    let only_group = request.payload.get("group_id").and_then(Value::as_str);
                    Library::open(&info.root).and_then(|library| {
                        let all = duplicate::list_review_groups(&library, plan_id)?;
                        let total = all.len();
                        let selected: Vec<_> = if let Some(gid) = only_group {
                            all.into_iter().filter(|g| g.group_id == gid).collect()
                        } else {
                            let start = cursor.min(total);
                            let end = start.saturating_add(limit).min(total);
                            all.into_iter().skip(start).take(end - start).collect()
                        };
                        let groups: Vec<Value> = selected
                            .into_iter()
                            .map(|group| {
                                let copy_total = group.copies.len();
                                let cstart = copies_cursor.min(copy_total);
                                let cend = cstart.saturating_add(copies_limit).min(copy_total);
                                json!({
                                    "group_id": group.group_id,
                                    "kind": group.kind,
                                    "review_only": group.review_only,
                                    "keeper": group.keeper,
                                    "copies": group.copies[cstart..cend],
                                    "copy_total": copy_total,
                                    "copies_next_cursor": (cend < copy_total).then_some(cend),
                                })
                            })
                            .collect();
                        let end = cursor.saturating_add(groups.len()).min(total);
                        Ok(json!({
                            "plan_id": plan_id,
                            "total": total,
                            "cursor": cursor,
                            "next_cursor": (end < total).then_some(end),
                            "groups": groups,
                        }))
                    })
                })(),
                "duplicate.decide" => (|| -> Result<Value> {
                    let plan_id = request
                        .payload
                        .get("plan_id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let raw_updates = request
                        .payload
                        .get("updates")
                        .cloned()
                        .unwrap_or(Value::Array(Vec::new()));
                    let parsed = serde_json::from_value::<Vec<Value>>(raw_updates)?;
                    let mut updates = Vec::with_capacity(parsed.len());
                    for item in parsed {
                        let path = item
                            .get("path")
                            .and_then(Value::as_str)
                            .ok_or_else(|| coded(ErrorCode::InvalidInput, "update needs path"))?;
                        let state = match item.get("state").and_then(Value::as_str) {
                            Some("keep") => DecisionState::Keep,
                            Some("remove") => DecisionState::Remove,
                            Some("undecided") | None => DecisionState::Undecided,
                            Some(other) => {
                                return Err(coded(
                                    ErrorCode::InvalidInput,
                                    format!("unknown review state {other}"),
                                ));
                            }
                        };
                        updates.push((RelPath::parse(path)?, state));
                    }
                    Library::open_for_write(&info.root).and_then(|library| {
                        let groups =
                            duplicate::update_review_decisions(&library, &plan_id, &updates)?;
                        Ok(json!({ "plan_id": plan_id, "groups": groups }))
                    })
                })(),
                "duplicate.clean.create" => {
                    let plan_id = request
                        .payload
                        .get("plan_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    Library::open_for_write(&info.root).and_then(|library| {
                        let plan = duplicate::create_clean_plan(&library, plan_id)?;
                        plan_summary(&library, &plan)
                    })
                }
                "trash.list" => {
                    Library::open(&info.root).and_then(|library| cached_trash_list(&library))
                }
                "trash.preview" => (|| -> Result<Value> {
                    let ids: Option<Vec<String>> = request
                        .payload
                        .get("ids")
                        .cloned()
                        .filter(|v| !v.is_null())
                        .map(serde_json::from_value)
                        .transpose()?;
                    Library::open(&info.root).and_then(|library| {
                        let preview = trash_flow::preview_empty_trash(&library, ids.as_deref())?;
                        Ok(serde_json::to_value(preview)?)
                    })
                })(),
                "trash.empty" => (|| -> Result<Value> {
                    let ids: Option<Vec<String>> = request
                        .payload
                        .get("ids")
                        .cloned()
                        .filter(|v| !v.is_null())
                        .map(serde_json::from_value)
                        .transpose()?;
                    Library::open_for_write(&info.root).and_then(|library| {
                        let report = trash_flow::empty_trash(&library, ids.as_deref(), true)?;
                        Ok(serde_json::to_value(report)?)
                    })
                })(),
                "trash.restore.plan" => (|| -> Result<Value> {
                    let ids: Vec<String> = request
                        .payload
                        .get("ids")
                        .cloned()
                        .map(serde_json::from_value)
                        .transpose()?
                        .unwrap_or_default();
                    Library::open_for_write(&info.root).and_then(|library| {
                        let plan = trash_flow::create_restore_plan(&library, &ids)?;
                        plan_summary(&library, &plan)
                    })
                })(),
                "library.empty_dirs.preview" => Library::open(&info.root)
                    .and_then(|library| preview_empty_dirs_cached(&library)),
                "library.empty_dirs.clean" => {
                    Library::open_for_write(&info.root).and_then(|library| {
                        let report = sift_media_core::empty_dirs::clean_empty_dirs(library.root())?;
                        invalidate_empty_dirs_cache(&library);
                        Ok(serde_json::to_value(report)?)
                    })
                }
                _ => Err(coded(
                    ErrorCode::InvalidInput,
                    format!("unknown operation: {op}"),
                )),
            }
        }
    };
    match result {
        Ok(value) => Response::ok(request.request_id, value).to_json(),
        Err(err) => Response::from_anyhow(request.request_id, stage, &err).to_json(),
    }
}

fn parse_granularity(value: Option<&str>) -> Result<Granularity> {
    match value.unwrap_or("week") {
        "year" => Ok(Granularity::Year),
        "month" => Ok(Granularity::Month),
        "week" => Ok(Granularity::Week),
        other => bail!(coded(
            ErrorCode::InvalidInput,
            format!("invalid granularity: {other}")
        )),
    }
}

fn parse_layout(value: Option<&str>) -> Result<Layout> {
    match value.unwrap_or("flat") {
        "flat" => Ok(Layout::Flat),
        "preserve" => Ok(Layout::Preserve),
        other => bail!(coded(
            ErrorCode::InvalidInput,
            format!("invalid layout: {other}")
        )),
    }
}

fn apply_job(job: Arc<Job>, info: SessionInfo, plan_id: String) -> Result<Value> {
    let library = Library::open_for_write(&info.root)?;
    let cancel = job.cancel.clone();
    let progress_job = Arc::clone(&job);
    let progress = Progress::events("plan.apply", &info.cache_dir, cancel, move |event| {
        progress_job.update_progress(&event);
    });
    let report = apply_plan_with_progress(&library, &plan_id, &progress)?;
    serde_json::to_value(report).map_err(Into::into)
}

fn undo_apply_job(
    job: Arc<Job>,
    info: SessionInfo,
    plan_id: String,
    operation_id: String,
) -> Result<Value> {
    let library = Library::open_for_write(&info.root)?;
    let plan = load_stored_plan(&library, &plan_id)?;
    let move_count = plan
        .items
        .iter()
        .filter(|i| i.action == PlanAction::Move)
        .count()
        + plan
            .restore
            .as_ref()
            .map(|body| {
                body.items
                    .iter()
                    .filter(|i| i.action == PlanAction::Move)
                    .count()
            })
            .unwrap_or(0);
    let cancel = job.cancel.clone();
    let progress_job = Arc::clone(&job);
    let progress = Progress::events("undo.apply", &info.cache_dir, cancel, move |event| {
        progress_job.update_progress(&event);
    });
    let report = apply_plan_with_progress(&library, &plan_id, &progress)?;
    let all_restored = report.failed == 0 && report.moved as usize == move_count;
    mark_operation_undone(&library, &operation_id, &plan, all_restored)?;
    Ok(json!({
        "undo_of": operation_id,
        "all_restored": all_restored,
        "plan_id": plan_id,
        "apply": report,
    }))
}

pub fn start_job(handle: u64, request_json: &str) -> String {
    let request = match parse_request(request_json) {
        Ok(request) => request,
        Err(response) => return response.to_json(),
    };
    let stage: &'static str = match request.op.as_str() {
        "library.scan" => "library.scan",
        "plan.create" => "plan.create",
        "plan.apply" => "plan.apply",
        "undo.apply" => "undo.apply",
        _ => {
            return Response::error(
                request.request_id,
                ErrorCode::InvalidInput,
                "protocol.op",
                "unknown job operation",
            )
            .to_json();
        }
    };
    let spawned = match request.op.as_str() {
        "library.scan" => session::spawn_job(handle, stage, move |job, info| {
            let library = Library::open_for_write(&info.root)?;
            let progress_job = Arc::clone(&job);
            let progress = Progress::events(
                "library.scan",
                &info.cache_dir,
                job.cancel.clone(),
                move |event| progress_job.update_progress(&event),
            );
            let summary = scan_library_with_progress(&library, &info.cache_dir, Some(&progress))?;
            serde_json::to_value(summary).map_err(Into::into)
        }),
        "plan.create" => {
            let mode_str = request
                .payload
                .get("mode")
                .and_then(Value::as_str)
                .unwrap_or("date");
            let mode_label = mode_str.to_string();
            let granularity =
                match parse_granularity(request.payload.get("granularity").and_then(Value::as_str))
                {
                    Ok(v) => v,
                    Err(err) => {
                        return Response::from_anyhow(request.request_id, stage, &err).to_json();
                    }
                };
            let layout = match parse_layout(request.payload.get("layout").and_then(Value::as_str)) {
                Ok(v) => v,
                Err(err) => {
                    return Response::from_anyhow(request.request_id, stage, &err).to_json();
                }
            };
            let date_source = match request.payload.get("date_source").and_then(Value::as_str) {
                Some("created") => FileDateSource::Created,
                _ => FileDateSource::Modified,
            };
            let include_exact_duplicates = request
                .payload
                .get("include_exact_duplicates")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            session::spawn_job(handle, stage, move |job, info| {
                if job.cancel.is_cancelled() {
                    bail!(coded(ErrorCode::Cancelled, "plan creation stopped"));
                }
                let timing = std::env::var_os("SIFT_TIMING").is_some();
                let started = std::time::Instant::now();
                let library = Library::open_for_write(&info.root)?;
                if timing {
                    eprintln!("sift timing open_library {:?}", started.elapsed());
                }
                let progress_job = Arc::clone(&job);
                let progress = Progress::events(
                    "plan.create",
                    &info.cache_dir,
                    job.cancel.clone(),
                    move |event| progress_job.update_progress(&event),
                );
                let index_started = std::time::Instant::now();
                let indexed =
                    sift_media_core::library_scan::seed_index_cache(&library, &info.cache_dir);
                if !indexed && include_exact_duplicates {
                    scan_library_with_progress(&library, &info.cache_dir, Some(&progress))?;
                    sift_media_core::library_scan::seed_index_cache(&library, &info.cache_dir);
                }
                if timing {
                    eprintln!(
                        "sift timing index {:?} reused={}",
                        index_started.elapsed(),
                        indexed
                    );
                }
                let plan_started = std::time::Instant::now();
                if job.cancel.is_cancelled() {
                    bail!(coded(ErrorCode::Cancelled, "plan creation stopped"));
                }
                let mut plan = create_plan_for_mode_name_with_progress(
                    &library,
                    &mode_label,
                    Some(granularity),
                    layout,
                    date_source,
                    Some(&progress),
                )?;
                if job.cancel.is_cancelled() {
                    bail!(coded(ErrorCode::Cancelled, "plan creation stopped"));
                }
                if timing {
                    eprintln!("sift timing build_plan {:?}", plan_started.elapsed());
                }
                let dup_started = std::time::Instant::now();
                if include_exact_duplicates {
                    duplicate::attach_exact_duplicates(&library, &info.cache_dir, &mut plan)?;
                }
                if timing {
                    eprintln!("sift timing duplicates {:?}", dup_started.elapsed());
                }
                if job.cancel.is_cancelled() {
                    bail!(coded(ErrorCode::Cancelled, "plan creation stopped"));
                }
                let store_started = std::time::Instant::now();
                store_new_plan(&library, &plan)?;
                let summary = plan_summary(&library, &plan);
                if timing {
                    eprintln!("sift timing store_summary {:?}", store_started.elapsed());
                }
                summary
            })
        }
        "plan.apply" => {
            let plan_id = match request.payload.get("plan_id").and_then(Value::as_str) {
                Some(id) => id.to_string(),
                None => {
                    return Response::error(
                        request.request_id,
                        ErrorCode::InvalidInput,
                        stage,
                        "plan_id is required",
                    )
                    .to_json();
                }
            };
            session::spawn_job(handle, stage, move |job, info| {
                apply_job(job, info, plan_id)
            })
        }
        "undo.apply" => {
            let plan_id = request
                .payload
                .get("plan_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let operation_id = request
                .payload
                .get("operation_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if plan_id.is_empty() || operation_id.is_empty() {
                return Response::error(
                    request.request_id,
                    ErrorCode::InvalidInput,
                    stage,
                    "plan_id and operation_id are required",
                )
                .to_json();
            }
            session::spawn_job(handle, stage, move |job, info| {
                undo_apply_job(job, info, plan_id, operation_id)
            })
        }
        _ => unreachable!(),
    };
    match spawned {
        Ok(job_id) => Response::ok(request.request_id, json!({ "job_id": job_id })).to_json(),
        Err(err) => Response::from_anyhow(request.request_id, stage, &err).to_json(),
    }
}

pub fn close(handle: u64) -> String {
    match session::close(handle) {
        Ok(result) => Response::ok(None, result).to_json(),
        Err(err) => Response::from_anyhow(None, "session.close", &err).to_json(),
    }
}
