use crate::session::{self, Job, SessionInfo};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sift_media_core::duplicate;
use sift_media_core::error::{ErrorCode, coded, error_code};
use sift_media_core::history;
use sift_media_core::library::Library;
use sift_media_core::library_scan::scan_library;
use sift_media_core::modes::{OneByOneSession, create_plan_for_mode_name, one_by_one_queue};
use sift_media_core::paths::RelPath;
use sift_media_core::plan::{
    FileDateSource, Granularity, Layout, PlanAction, PlanFile, PlanStatus, load_stored_plan,
    replace_plan, store_new_plan,
};
use sift_media_core::plan_apply::apply_plan_with_progress;
use sift_media_core::plan_edit::{EditRequest, edit_plan, preview_edit};
use sift_media_core::portable_trash;
use sift_media_core::progress::Progress;
use sift_media_core::review::DecisionState;
use sift_media_core::source_scan;
use sift_media_core::trash_flow;
use sift_media_core::undo_plan::{mark_operation_undone, prepare_undo};
use std::collections::{BTreeMap, HashMap};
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

struct OneByOneState {
    include_sorted: bool,
    session: Option<OneByOneSession>,
    finished: bool,
    moved_count: usize,
    message: Option<String>,
}

fn one_by_one_state() -> &'static Mutex<HashMap<u64, OneByOneState>> {
    static STATE: OnceLock<Mutex<HashMap<u64, OneByOneState>>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn one_by_one_session_json(state: &OneByOneState) -> Value {
    let current = state.session.as_ref().and_then(|s| s.current()).map(|rel| {
        let path = rel.as_str();
        json!({
            "id": path,
            "name": path.rsplit('/').next().unwrap_or(path),
            "path": path,
            "preview_kind": if path.to_ascii_lowercase().ends_with(".mp4") || path.to_ascii_lowercase().ends_with(".mov") { "video" } else { "photo" }
        })
    });
    let (position, total, can_undo) = match &state.session {
        Some(session) => (session.index() + 1, session.len(), session.live_count() > 0),
        None => (0, 0, false),
    };
    json!({
        "active": state.session.is_some() && !state.finished,
        "current": current,
        "position": position,
        "total": total,
        "moved_count": if state.session.is_some() { state.session.as_ref().map(|s| s.live_count()).unwrap_or(state.moved_count) } else { state.moved_count },
        "can_undo_last": can_undo,
        "finished": state.finished,
        "message": state.message,
    })
}

#[cfg(feature = "semantic")]
fn semantic_op(info: &SessionInfo, op: &str, payload: &Value) -> Result<Value> {
    use sift_media_core::progress::CancelToken;
    use sift_media_core::semantic;
    let library = Library::open(&info.root)?;
    let model_id = payload.get("model_id").and_then(Value::as_str);
    if op == "semantic.index" {
        let resolved = sift_media_core::model_manifest::resolve_model_id(model_id)?;
        let dir_name = resolved.replace('/', "__");
        let model_dir = payload
            .get("model_dir")
            .and_then(Value::as_str)
            .map(PathBuf::from)
            .unwrap_or_else(|| info.cache_dir.join("models").join(&dir_name));
        let recipe = payload
            .get("recipe_id")
            .and_then(Value::as_str)
            .unwrap_or("rust-image-v1");
        let batch = payload
            .get("batch_size")
            .and_then(Value::as_u64)
            .unwrap_or(4) as usize;
        let cancel = CancelToken::new();
        let report = semantic::index_images(
            &library,
            &semantic::IndexOptions {
                model_id,
                model_dir: &model_dir,
                cache_dir: &info.cache_dir,
                recipe_id: recipe,
                batch_size: batch,
                cancel: &cancel,
            },
        )?;
        return serde_json::to_value(report).map_err(Into::into);
    }
    if op == "semantic.groups" {
        let groups = semantic::list_groups(
            &library,
            &info.cache_dir,
            model_id,
            payload
                .get("recipe_id")
                .and_then(Value::as_str)
                .unwrap_or("rust-image-v1"),
            payload.get("k").and_then(Value::as_u64).unwrap_or(10) as usize,
            payload
                .get("threshold")
                .and_then(Value::as_f64)
                .unwrap_or(0.80) as f32,
        )?;
        return Ok(json!({ "groups": groups }));
    }
    let resolved = sift_media_core::model_manifest::resolve_model_id(model_id)?;
    let manifest = sift_media_core::model_manifest::manifest_for(resolved)?;
    let kind = match payload
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or("groups")
    {
        "tags" => sift_media_core::materialize::ViewKind::Tags,
        _ => sift_media_core::materialize::ViewKind::Groups,
    };
    let raw_sources: Vec<String> = payload
        .get("sources")
        .cloned()
        .map(serde_json::from_value)
        .transpose()?
        .unwrap_or_default();
    let mut sources = Vec::with_capacity(raw_sources.len());
    for source in raw_sources {
        sources.push(sift_media_core::paths::RelPath::parse(&source)?);
    }
    let request = sift_media_core::materialize::MaterializeRequest {
        kind,
        view_id: payload
            .get("view_id")
            .and_then(Value::as_str)
            .unwrap_or("group")
            .to_string(),
        label: payload
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("Group")
            .to_string(),
        model_id: resolved.to_string(),
        model_revision: manifest.revision.to_string(),
        recipe_id: payload
            .get("recipe_id")
            .and_then(Value::as_str)
            .unwrap_or("rust-image-v1")
            .to_string(),
        taxonomy_hash: payload
            .get("taxonomy_hash")
            .and_then(Value::as_str)
            .map(str::to_string),
        sources,
        copy: payload.get("copy").and_then(Value::as_bool).unwrap_or(true),
    };
    let write_library = Library::open_for_write(&info.root)?;
    let plan = sift_media_core::materialize::create_materialization_plan(&write_library, &request)?;
    store_new_plan(&write_library, &plan)?;
    plan_summary(&write_library, &plan)
}

#[cfg(not(feature = "semantic"))]
fn semantic_op(_info: &SessionInfo, op: &str, _payload: &Value) -> Result<Value> {
    bail!(coded(
        ErrorCode::InvalidInput,
        format!(
            "{op} requires the semantic build of sift-mobile-ffi; G-ONNX, G-MEMORY, and G-LICENSE remain open"
        )
    ))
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
                "trash.empty", "trash.restore.plan", "busy_days.list", "semantic.index", "semantic.groups", "semantic.materialize", "job.status", "job.cancel"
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

fn plan_summary(library: &Library, plan: &PlanFile) -> Result<Value> {
    let revision = library.read_revision()?;
    let count = |action: PlanAction| plan.items.iter().filter(|i| i.action == action).count();
    let stale = plan.status == PlanStatus::Sealed && plan.base_revision != revision;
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
        "copies": count(PlanAction::Copy),
        "skips": count(PlanAction::Skip),
        "excluded": count(PlanAction::Exclude),
        "in_place": count(PlanAction::InPlace),
        "blocked": count(PlanAction::Blocked),
        "warnings": plan.warnings,
    }))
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
    merge_groups: Vec<(Vec<String>, String)>,
    #[serde(default)]
    split_groups: Vec<String>,
    #[serde(default)]
    day_names: Vec<(String, Option<String>)>,
}

impl From<EditPayload> for EditRequest {
    fn from(value: EditPayload) -> Self {
        Self {
            exclude: value.exclude,
            include: value.include,
            skip_groups: value.skip_groups,
            unskip_groups: value.unskip_groups,
            rename_groups: value.rename_groups,
            merge_groups: value.merge_groups,
            split_groups: value.split_groups,
            day_names: value.day_names,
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
                        let plan = load_stored_plan(&library, plan_id)?;
                        plan_summary(&library, &plan)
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
                        let plan = load_stored_plan(&library, plan_id)?;
                        let total = plan.groups.len();
                        let start = cursor.min(total);
                        let end = start.saturating_add(limit).min(total);
                        let groups: Vec<Value> = plan.groups[start..end]
                            .iter()
                            .map(|group| {
                                let items: Vec<_> = plan
                                    .items
                                    .iter()
                                    .filter(|item| {
                                        item.group_id.as_deref() == Some(group.group_id.as_str())
                                    })
                                    .collect();
                                let size_bytes: u64 = items.iter().map(|item| item.size).sum();
                                let has_attention = items
                                    .iter()
                                    .any(|item| matches!(item.action, PlanAction::Blocked));
                                json!({
                                    "group_id": group.group_id,
                                    "label": group.label,
                                    "destination": group.destination,
                                    "item_count": group.item_count,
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
                        let plan = load_stored_plan(&library, plan_id)?;
                        let all: Vec<_> = plan
                            .items
                            .iter()
                            .filter(|item| {
                                group.is_none_or(|g| item.group_id.as_deref() == Some(g))
                            })
                            .collect();
                        let total = all.len();
                        let start = cursor.min(total);
                        let end = start.saturating_add(limit).min(total);
                        let items: Vec<Value> = all[start..end]
                            .iter()
                            .map(|item| serde_json::to_value(item))
                            .collect::<std::result::Result<_, _>>()?;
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
                "duplicate.groups" => {
                    let plan_id = request
                        .payload
                        .get("plan_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    Library::open(&info.root).and_then(|library| {
                        let groups = duplicate::list_review_groups(&library, plan_id)?;
                        Ok(json!({ "plan_id": plan_id, "groups": groups }))
                    })
                }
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
                "trash.list" => Library::open(&info.root).and_then(|library| {
                    let items = portable_trash::active_sidecars(&library)?;
                    Ok(json!({ "items": items }))
                }),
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
                "one_by_one.options" => {
                    let include_sorted = one_by_one_state()
                        .lock()
                        .ok()
                        .and_then(|s| s.get(&handle).map(|v| v.include_sorted))
                        .unwrap_or(false);
                    Library::open(&info.root).and_then(|library| {
                        let default_count = one_by_one_queue(&library, false, &[]).map(|q| q.len()).unwrap_or(0);
                        let sorted_count = one_by_one_queue(&library, true, &[]).map(|q| q.len()).unwrap_or(0);
                        let slots: Vec<Value> = library.meta().one_by_one_slots.iter().map(|slot| {
                            json!({
                                "name": slot.name,
                                "path": slot.path,
                                "external": slot.scope == sift_media_core::plan::PathScope::External,
                            })
                        }).collect();
                        Ok(json!({
                            "include_sorted": include_sorted,
                            "default_queue_count": default_count,
                            "sorted_queue_count": sorted_count,
                            "slots": slots,
                            "max_slots": 10,
                        }))
                    })
                }
                "one_by_one.set_include_sorted" => {
                    let enabled = request.payload.get("enabled").and_then(Value::as_bool).unwrap_or(false);
                    if let Ok(mut states) = one_by_one_state().lock() {
                        states.entry(handle).or_insert(OneByOneState {
                            include_sorted: enabled,
                            session: None,
                            finished: false,
                            moved_count: 0,
                            message: None,
                        });
                        if let Some(state) = states.get_mut(&handle) {
                            state.include_sorted = enabled;
                        }
                    }
                    return Response::ok(
                        request.request_id.clone(),
                        json!({ "include_sorted": enabled }),
                    )
                    .to_json();
                }
                "one_by_one.start" => (|| -> Result<Value> {
                    let include_sorted = one_by_one_state()
                        .lock()
                        .ok()
                        .and_then(|s| s.get(&handle).map(|v| v.include_sorted))
                        .unwrap_or(false);
                    Library::open_for_write(&info.root).and_then(|library| {
                        let session = OneByOneSession::new(library, include_sorted, Vec::new())?;
                        let mut states = one_by_one_state().lock().map_err(|_| coded(ErrorCode::Internal, "one by one state lock"))?;
                        let state = states.entry(handle).or_insert(OneByOneState {
                            include_sorted,
                            session: None,
                            finished: false,
                            moved_count: 0,
                            message: None,
                        });
                        state.session = Some(session);
                        state.finished = false;
                        state.message = None;
                        Ok(one_by_one_session_json(state))
                    })
                })(),
                "one_by_one.session" => (|| -> Result<Value> {
                    let states = one_by_one_state().lock().map_err(|_| coded(ErrorCode::Internal, "one by one state lock"))?;
                    let state = states.get(&handle).map(one_by_one_session_json).unwrap_or_else(|| json!({
                        "active": false, "current": null, "position": 0, "total": 0,
                        "moved_count": 0, "can_undo_last": false, "finished": false, "message": null
                    }));
                    Ok(state)
                })(),
                "one_by_one.move" | "one_by_one.not_needed" | "one_by_one.skip" | "one_by_one.previous" | "one_by_one.undo_last" | "one_by_one.finish" => (|| -> Result<Value> {
                    let mut states = one_by_one_state().lock().map_err(|_| coded(ErrorCode::Internal, "one by one state lock"))?;
                    let state = states.entry(handle).or_insert(OneByOneState {
                        include_sorted: false,
                        session: None,
                        finished: false,
                        moved_count: 0,
                        message: None,
                    });
                    let result: Result<()> = (|| {
                        match request.op.as_str() {
                            "one_by_one.finish" => {
                                if let Some(session) = state.session.as_mut() {
                                    state.moved_count = session.live_count();
                                    session.done()?;
                                }
                                state.session = None;
                                state.finished = true;
                                state.message = Some("Finished One by one.".into());
                            }
                            _ => {
                                let session = state.session.as_mut().ok_or_else(|| coded(ErrorCode::Conflict, "no active One by one session"))?;
                                match request.op.as_str() {
                                    "one_by_one.move" => {
                                        let slot = request.payload.get("slot").and_then(Value::as_str);
                                        session.move_to(slot, false)?;
                                    }
                                    "one_by_one.not_needed" => { session.move_to(None, true)?; }
                                    "one_by_one.skip" => { session.next(); }
                                    "one_by_one.previous" => { session.back(); }
                                    "one_by_one.undo_last" => { session.undo_last()?; }
                                    _ => {}
                                }
                            }
                        }
                        Ok(())
                    })();
                    if let Err(err) = result {
                        state.message = Some(err.to_string());
                    }
                    Ok(one_by_one_session_json(state))
                })(),
                "one_by_one.add_slot" | "one_by_one.remove_slot" => {
                    let name = request.payload.get("name").and_then(Value::as_str).unwrap_or("");
                    Library::open_for_write(&info.root).and_then(|mut library| {
                        if request.op == "one_by_one.add_slot" {
                            let path = request.payload.get("path").and_then(Value::as_str).unwrap_or("");
                            library.add_one_by_one_slot(name, path)?;
                        } else {
                            library.remove_one_by_one_slot(name)?;
                        }
                        Ok(json!({ "ok": true }))
                    })
                }
                "semantic.index" | "semantic.groups" | "semantic.materialize" => semantic_op(&info, &op, &request.payload),
                "busy_days.list" => {
                    Library::open(&info.root).and_then(|library| {
                        let (files, _) = source_scan::media_sources(&library, false)?;
                        let months = [
                            "January", "February", "March", "April", "May", "June",
                            "July", "August", "September", "October", "November", "December",
                        ];
                        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
                        for file in files {
                            if file.kind == "image" {
                                if let Some(date) = file.date {
                                    *counts.entry(date).or_default() += 1;
                                }
                            }
                        }
                        let mut days = Vec::new();
                        for (date, photos) in counts {
                            if photos < 11 {
                                continue;
                            }
                            let (year, month, _day) = sift_media_core::dates::parse_ymd(&date).ok_or_else(|| {
                                coded(ErrorCode::InvalidInput, format!("invalid date {date}"))
                            })?;
                            let month_name = months.get(month.saturating_sub(1) as usize).copied().unwrap_or("Month");
                            days.push(json!({
                                "date": date,
                                "photo_count": photos,
                                "folder_preview": format!("Sift/Dates/SmartDays/{year}/{month:02}-{month_name}"),
                            }));
                        }
                        Ok(json!({ "days": days }))
                    })
                }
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
        .count();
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
        "library.scan" => session::spawn_job(handle, stage, move |_job, info| {
            let library = Library::open_for_write(&info.root)?;
            let summary = scan_library(&library, &info.cache_dir)?;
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
            let day_names: BTreeMap<String, String> = request
                .payload
                .get("day_names")
                .cloned()
                .map(serde_json::from_value)
                .transpose()
                .unwrap_or_default()
                .unwrap_or_default();
            let gap_hours = request
                .payload
                .get("gap_hours")
                .and_then(Value::as_u64)
                .unwrap_or(6) as u32;
            let min_files = request
                .payload
                .get("min_files")
                .and_then(Value::as_u64)
                .unwrap_or(10) as usize;
            let date_source = match request.payload.get("date_source").and_then(Value::as_str) {
                Some("created") => FileDateSource::Created,
                _ => FileDateSource::Modified,
            };
            session::spawn_job(handle, stage, move |job, info| {
                if job.cancel.is_cancelled() {
                    bail!(coded(ErrorCode::Cancelled, "plan creation stopped"));
                }
                let library = Library::open_for_write(&info.root)?;
                let plan = create_plan_for_mode_name(
                    &library,
                    &mode_label,
                    Some(granularity),
                    layout,
                    day_names.clone(),
                    gap_hours,
                    min_files,
                    date_source,
                )?;
                if job.cancel.is_cancelled() {
                    bail!(coded(ErrorCode::Cancelled, "plan creation stopped"));
                }
                store_new_plan(&library, &plan)?;
                plan_summary(&library, &plan)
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
