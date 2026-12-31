use anyhow::Result;
use serde_json::{Value, json};
use sift_media_core::error::{ErrorCode, coded, error_code};
use sift_media_core::progress::{CancelToken, ProgressEvent};
use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Debug, Clone)]
pub struct SessionInfo {
    pub root: PathBuf,
    pub cache_dir: PathBuf,
}

pub struct Job {
    pub id: String,
    pub handle: u64,
    pub cancel: CancelToken,
    state: Mutex<JobState>,
}

struct JobState {
    status: String,
    phase: String,
    done: u64,
    total: u64,
    unit: String,
    message: String,
    result: Option<Value>,
    error: Option<Value>,
}

struct Engine {
    next_handle: u64,
    next_job: u64,
    sessions: HashMap<u64, SessionInfo>,
    jobs: HashMap<String, Arc<Job>>,
    active_roots: HashSet<PathBuf>,
}

fn engine() -> &'static Mutex<Engine> {
    static ENGINE: OnceLock<Mutex<Engine>> = OnceLock::new();
    ENGINE.get_or_init(|| {
        Mutex::new(Engine {
            next_handle: 1,
            next_job: 1,
            sessions: HashMap::new(),
            jobs: HashMap::new(),
            active_roots: HashSet::new(),
        })
    })
}

fn lock() -> std::sync::MutexGuard<'static, Engine> {
    engine().lock().unwrap_or_else(|e| e.into_inner())
}

fn error_value(code: ErrorCode, stage: &str, message: impl Into<String>) -> Value {
    json!({
        "code": code.as_str(),
        "stage": stage,
        "message": message.into(),
        "retryable": code.retryable(),
        "hint": code.hint(),
    })
}

fn anyhow_error_value(stage: &str, err: &anyhow::Error) -> Value {
    let code = error_code(err);
    error_value(code, stage, format!("{err:#}"))
}

impl Job {
    fn new(id: String, handle: u64) -> Self {
        Self {
            id,
            handle,
            cancel: CancelToken::new(),
            state: Mutex::new(JobState {
                status: "queued".into(),
                phase: "queued".into(),
                done: 0,
                total: 0,
                unit: "items".into(),
                message: "Queued".into(),
                result: None,
                error: None,
            }),
        }
    }

    fn set_running(&self) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        st.status = "running".into();
        st.phase = "starting".into();
        st.message = "Starting".into();
    }

    pub fn update_progress(&self, event: &ProgressEvent) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if st.result.is_some() || st.error.is_some() {
            return;
        }
        st.phase = event.phase.clone();
        st.done = event.done;
        st.total = event.total;
        st.unit = event.unit.clone();
        st.message = event.message.clone();
    }

    fn finish_ok(&self, result: Value) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        st.status = "succeeded".into();
        st.result = Some(result);
    }

    fn finish_err(&self, status: &str, error: Value) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        st.status = status.into();
        st.error = Some(error);
    }

    fn terminal(&self) -> bool {
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        st.result.is_some() || st.error.is_some()
    }

    fn snapshot(&self) -> Value {
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        json!({
            "job_id": self.id,
            "state": st.status,
            "progress": {
                "phase": st.phase,
                "done": st.done,
                "total": st.total,
                "unit": st.unit,
                "message": st.message,
                "stopping": self.cancel.is_cancelled(),
            },
            "result": st.result,
            "error": st.error,
        })
    }
}

pub fn register(root: &Path, cache_dir: &Path) -> Result<u64> {
    let root = root
        .canonicalize()
        .unwrap_or_else(|_| sift_media_core::fsutil::resolve_existing(root));
    let mut eng = lock();
    let handle = eng.next_handle;
    if handle == u64::MAX || eng.sessions.len() >= 64 {
        return Err(coded(ErrorCode::Internal, "session limit reached"));
    }
    eng.next_handle += 1;
    eng.sessions.insert(
        handle,
        SessionInfo {
            root,
            cache_dir: cache_dir.to_path_buf(),
        },
    );
    Ok(handle)
}

pub fn session(handle: u64) -> Result<SessionInfo> {
    lock()
        .sessions
        .get(&handle)
        .cloned()
        .ok_or_else(|| coded(ErrorCode::InvalidInput, "invalid session handle"))
}

pub fn close(handle: u64) -> Result<Value> {
    let mut eng = lock();
    if !eng.sessions.contains_key(&handle) {
        return Err(coded(ErrorCode::InvalidInput, "invalid session handle"));
    }
    if eng
        .jobs
        .values()
        .any(|job| job.handle == handle && !job.terminal())
    {
        return Err(coded(
            ErrorCode::Conflict,
            "a job is still running; stop it or wait for it to finish",
        ));
    }
    eng.sessions.remove(&handle);
    eng.jobs.retain(|_, job| job.handle != handle);
    Ok(json!({ "closed": true }))
}

pub fn spawn_job<F>(handle: u64, stage: &'static str, run: F) -> Result<String>
where
    F: FnOnce(Arc<Job>, SessionInfo) -> Result<Value> + Send + 'static,
{
    let info = session(handle)?;
    let mut eng = lock();
    if eng.active_roots.contains(&info.root) {
        return Err(coded(
            ErrorCode::CatalogBusy,
            "another job is active for this library",
        ));
    }
    let id = format!("j-{}", eng.next_job);
    eng.next_job += 1;
    let job = Arc::new(Job::new(id.clone(), handle));
    eng.active_roots.insert(info.root.clone());
    eng.jobs.insert(id.clone(), Arc::clone(&job));
    drop(eng);

    std::thread::spawn(move || {
        job.set_running();
        let outcome = catch_unwind(AssertUnwindSafe(|| run(Arc::clone(&job), info)));
        let result = match outcome {
            Ok(result) => result,
            Err(_) => Err(coded(ErrorCode::Internal, "native job panicked")),
        };
        {
            let mut eng = lock();
            if let Some(job) = eng.jobs.get(&job.id) {
                let root = eng.sessions.get(&job.handle).map(|s| s.root.clone());
                if let Some(root) = root {
                    eng.active_roots.remove(&root);
                }
            }
        }
        match result {
            Ok(value) => job.finish_ok(value),
            Err(err) => {
                let code = error_code(&err);
                let status = if code == ErrorCode::Cancelled {
                    "stopped"
                } else {
                    "failed"
                };
                job.finish_err(status, anyhow_error_value(stage, &err));
            }
        }
    });
    Ok(id)
}

pub fn job(handle: u64, job_id: &str) -> Result<Arc<Job>> {
    let eng = lock();
    if !eng.sessions.contains_key(&handle) {
        return Err(coded(ErrorCode::InvalidInput, "invalid session handle"));
    }
    eng.jobs
        .get(job_id)
        .filter(|job| job.handle == handle)
        .cloned()
        .ok_or_else(|| coded(ErrorCode::NotFound, "job not found"))
}

pub fn job_status(handle: u64, job_id: &str) -> Result<Value> {
    Ok(job(handle, job_id)?.snapshot())
}

pub fn cancel_job(handle: u64, job_id: &str) -> Result<Value> {
    let job = job(handle, job_id)?;
    if job.terminal() {
        return Ok(json!({ "accepted": false, "job_id": job_id, "state": "terminal" }));
    }
    job.cancel.cancel();
    Ok(json!({ "accepted": true, "job_id": job_id, "state": "stopping" }))
}

pub fn active_root(root: &Path) -> bool {
    lock().active_roots.contains(root)
}
