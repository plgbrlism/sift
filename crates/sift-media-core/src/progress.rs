use anyhow::Result;

use crate::error::{ErrorCode, coded};
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressMode {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ProgressEvent {
    pub op_id: String,
    pub phase: String,
    pub done: u64,
    pub total: u64,
    pub unit: String,
    pub message: String,
}

pub type ProgressEventHandler = Arc<dyn Fn(ProgressEvent) + Send + Sync + 'static>;

static PROGRESS_OP_SEQ: AtomicU64 = AtomicU64::new(0);

fn next_op_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = PROGRESS_OP_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{}-{}-{}", std::process::id(), nanos, seq)
}

struct State {
    phase: String,
    done: u64,
    total: u64,
    unit: String,
    last_event: Instant,
}

struct Inner {
    op_id: String,
    cancel: CancelToken,
    events: Option<ProgressEventHandler>,
    state: Mutex<State>,
}

#[derive(Clone)]
pub struct Progress {
    inner: Arc<Inner>,
}

impl Progress {
    pub fn new(_command: &str, _state_dir: &Path, _mode: ProgressMode) -> Self {
        Self::build(CancelToken::new(), None)
    }

    pub fn events(
        _command: &str,
        _state_dir: &Path,
        cancel: CancelToken,
        handler: impl Fn(ProgressEvent) + Send + Sync + 'static,
    ) -> Self {
        Self::build(cancel, Some(Arc::new(handler)))
    }

    fn build(cancel: CancelToken, events: Option<ProgressEventHandler>) -> Self {
        Self {
            inner: Arc::new(Inner {
                op_id: next_op_id(),
                cancel,
                events,
                state: Mutex::new(State {
                    phase: "start".into(),
                    done: 0,
                    total: 0,
                    unit: "items".into(),
                    last_event: Instant::now()
                        .checked_sub(Duration::from_secs(10))
                        .unwrap_or_else(Instant::now),
                }),
            }),
        }
    }

    pub fn op_id(&self) -> &str {
        &self.inner.op_id
    }

    pub fn cancel_token(&self) -> CancelToken {
        self.inner.cancel.clone()
    }

    pub fn is_cancelled(&self) -> bool {
        self.inner.cancel.is_cancelled()
    }

    pub fn check_cancel(&self) -> Result<()> {
        if self.is_cancelled() {
            return Err(coded(ErrorCode::Cancelled, "operation cancelled"));
        }
        Ok(())
    }

    fn emit(&self, st: &State) {
        if let Some(handler) = &self.inner.events {
            handler(ProgressEvent {
                op_id: self.inner.op_id.clone(),
                phase: st.phase.clone(),
                done: st.done,
                total: st.total,
                unit: st.unit.clone(),
                message: format!(
                    "{}: {} {}/{} {}",
                    self.inner.op_id, st.phase, st.done, st.total, st.unit
                ),
            });
        }
    }

    pub fn set_phase(&self, phase: &str, total: u64, unit: &str) {
        let st = {
            let mut st = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            st.phase = phase.to_string();
            st.total = total;
            st.done = 0;
            st.unit = unit.to_string();
            st.last_event = Instant::now();
            st
        };
        self.emit(&st);
    }

    fn update(&self, f: impl FnOnce(&mut State)) {
        let st = {
            let mut st = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut st);
            if self.inner.events.is_some()
                && (st.total <= 10 || st.last_event.elapsed() >= Duration::from_millis(50))
            {
                st.last_event = Instant::now();
                st
            } else {
                return;
            }
        };
        self.emit(&st);
    }

    pub fn inc(&self, n: u64) {
        self.update(|st| st.done = st.done.saturating_add(n));
    }

    pub fn finish(&self) {
        if self.inner.events.is_some() {
            let st = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            self.emit(&st);
        }
    }
}
