use anyhow::Result;

use crate::error::{ErrorCode, coded};
use indicatif::{ProgressBar, ProgressDrawTarget, ProgressStyle};
use serde::Serialize;
use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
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

#[derive(Debug, Serialize)]
pub struct StateSnapshot {
    pub pid: u32,
    pub command: String,
    pub phase: String,
    pub done: u64,
    pub total: u64,
    pub unit: String,
    pub frames: u64,
    pub failed: u64,
    pub rate_per_sec: f64,
    pub eta_sec: Option<f64>,
    pub elapsed_ms: u128,
    pub rss_bytes: Option<u64>,
    pub updated_at: u64,
}

struct State {
    phase: String,
    done: u64,
    total: u64,
    unit: String,
    frames: u64,
    failed: u64,
    last_write: Instant,
    last_plain: Instant,
    last_msg: Instant,
    last_bar_pos: u64,
}

struct Inner {
    command: String,
    op_id: String,
    out: PathBuf,
    enabled: bool,
    bar: Option<ProgressBar>,
    plain: bool,
    started: Instant,
    cancel: CancelToken,
    events: Option<ProgressEventHandler>,
    state: Mutex<State>,
}

#[derive(Clone)]
pub struct Progress {
    inner: Arc<Inner>,
}

#[cfg(target_os = "linux")]
fn rss_bytes() -> Option<u64> {
    let text = fs::read_to_string("/proc/self/statm").ok()?;
    let pages: u64 = text.split_whitespace().nth(1)?.parse().ok()?;
    Some(pages * 4096)
}

#[cfg(not(target_os = "linux"))]
fn rss_bytes() -> Option<u64> {
    None
}

fn progress_path(state: &Path) -> PathBuf {
    state.join("progress.json")
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn bar_style() -> ProgressStyle {
    ProgressStyle::with_template(
        "{msg} [{wide_bar:.cyan/blue}] {pos}/{len} ({percent}%) {per_sec} ETA {eta}",
    )
    .unwrap_or_else(|_| ProgressStyle::default_bar())
    .progress_chars("=>-")
}

impl Progress {
    #[cfg(test)]
    pub fn noop() -> Self {
        Self::build(
            "noop",
            Path::new(""),
            ProgressMode::Never,
            CancelToken::new(),
            None,
        )
    }

    pub fn new(command: &str, state_dir: &Path, mode: ProgressMode) -> Self {
        Self::build(command, state_dir, mode, CancelToken::new(), None)
    }

    pub fn new_with_cancel(
        command: &str,
        state_dir: &Path,
        mode: ProgressMode,
        cancel: CancelToken,
    ) -> Self {
        Self::build(command, state_dir, mode, cancel, None)
    }

    /// Event-only progress for service/GUI callers: no stderr, no progress file.
    pub fn events(
        command: &str,
        state_dir: &Path,
        cancel: CancelToken,
        handler: impl Fn(ProgressEvent) + Send + Sync + 'static,
    ) -> Self {
        Self::build(
            command,
            state_dir,
            ProgressMode::Never,
            cancel,
            Some(Arc::new(handler)),
        )
    }

    fn build(
        command: &str,
        state_dir: &Path,
        mode: ProgressMode,
        cancel: CancelToken,
        events: Option<ProgressEventHandler>,
    ) -> Self {
        let enabled = mode != ProgressMode::Never;
        let tty = enabled && std::io::stderr().is_terminal();
        let show_bar = enabled && matches!(mode, ProgressMode::Auto | ProgressMode::Always) && tty;
        let plain = enabled && !show_bar;
        let bar = if show_bar {
            let bar = ProgressBar::with_draw_target(None, ProgressDrawTarget::stderr());
            bar.set_style(bar_style());
            Some(bar)
        } else {
            None
        };
        let initial = Instant::now();
        Self {
            inner: Arc::new(Inner {
                command: command.to_string(),
                op_id: next_op_id(),
                out: state_dir.to_path_buf(),
                enabled,
                bar,
                plain,
                started: initial,
                cancel,
                events,
                state: Mutex::new(State {
                    phase: "start".into(),
                    done: 0,
                    total: 0,
                    unit: "items".into(),
                    frames: 0,
                    failed: 0,
                    last_write: initial
                        .checked_sub(Duration::from_secs(10))
                        .unwrap_or(initial),
                    last_plain: initial
                        .checked_sub(Duration::from_secs(10))
                        .unwrap_or(initial),
                    last_msg: initial
                        .checked_sub(Duration::from_secs(10))
                        .unwrap_or(initial),
                    last_bar_pos: 0,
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

    fn emit(&self, snapshot: &StateSnapshot) {
        if let Some(handler) = &self.inner.events {
            handler(ProgressEvent {
                op_id: self.inner.op_id.clone(),
                phase: snapshot.phase.clone(),
                done: snapshot.done,
                total: snapshot.total,
                unit: snapshot.unit.clone(),
                message: Self::message(snapshot),
            });
        }
    }

    fn snapshot(&self, st: &State) -> StateSnapshot {
        let elapsed = self.inner.started.elapsed().as_secs_f64();
        let elapsed_ms = self.inner.started.elapsed().as_millis();
        let rate = if elapsed > 0.05 {
            st.done as f64 / elapsed
        } else {
            0.0
        };
        let eta = if st.total > st.done && rate > 0.0 {
            Some((st.total - st.done) as f64 / rate)
        } else {
            None
        };
        StateSnapshot {
            pid: std::process::id(),
            command: self.inner.command.clone(),
            phase: st.phase.clone(),
            done: st.done,
            total: st.total,
            unit: st.unit.clone(),
            frames: st.frames,
            failed: st.failed,
            rate_per_sec: rate,
            eta_sec: eta,
            elapsed_ms,
            rss_bytes: rss_bytes(),
            updated_at: unix_secs(),
        }
    }

    fn message(snapshot: &StateSnapshot) -> String {
        let total = if snapshot.total > 0 {
            snapshot.total.to_string()
        } else {
            "?".into()
        };
        let mut msg = format!(
            "{}: {} {}/{} {} {:.1}/s",
            snapshot.command,
            snapshot.phase,
            snapshot.done,
            total,
            snapshot.unit,
            snapshot.rate_per_sec
        );
        if let Some(eta) = snapshot.eta_sec {
            msg.push_str(&format!(" eta {}s", eta.round() as u64));
        }
        if snapshot.frames > 0 {
            msg.push_str(&format!(" frames {}", snapshot.frames));
        }
        if snapshot.failed > 0 {
            msg.push_str(&format!(" failed {}", snapshot.failed));
        }
        if let Some(rss) = snapshot.rss_bytes {
            msg.push_str(&format!(" rss {}MB", rss / 1_048_576));
        }
        msg
    }

    fn write_state(&self, snapshot: &StateSnapshot, path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = path.with_file_name(format!(".progress.json.sift-tmp-{}", std::process::id()));
        if let Ok(text) = serde_json::to_string_pretty(snapshot) {
            if fs::write(&tmp, format!("{text}\n")).is_ok() {
                let _ = fs::rename(&tmp, path);
            } else {
                let _ = fs::remove_file(&tmp);
            }
        }
    }

    pub fn set_phase(&self, phase: &str, total: u64, unit: &str) {
        let path = progress_path(&self.inner.out);
        let snapshot = {
            let mut st = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            st.phase = phase.to_string();
            st.total = total;
            st.done = 0;
            st.unit = unit.to_string();
            st.frames = 0;
            st.failed = 0;
            st.last_write = Instant::now();
            st.last_plain = Instant::now();
            st.last_msg = Instant::now();
            st.last_bar_pos = 0;
            let snap = self.snapshot(&st);
            if self.inner.plain {
                eprintln!("{}", Self::message(&snap));
            }
            snap
        };
        if let Some(bar) = &self.inner.bar {
            bar.set_length(total);
            bar.set_position(0);
            bar.set_message(Self::message(&snapshot));
        }
        if self.inner.enabled {
            self.write_state(&snapshot, &path);
        }
        self.emit(&snapshot);
    }

    fn refresh_bar(&self, st: &mut State, snapshot: &StateSnapshot) {
        if let Some(bar) = &self.inner.bar {
            if st.done != st.last_bar_pos {
                bar.set_position(st.done);
                st.last_bar_pos = st.done;
            }
            if st.last_msg.elapsed() >= Duration::from_millis(100) {
                bar.set_message(Self::message(snapshot));
                st.last_msg = Instant::now();
            }
        }
    }

    fn maybe_plain(st: &mut State, snapshot: &StateSnapshot, plain: bool) {
        if plain && st.last_plain.elapsed() >= Duration::from_secs(10) {
            eprintln!("{}", Self::message(snapshot));
            st.last_plain = Instant::now();
        }
    }

    fn update(&self, f: impl FnOnce(&mut State)) {
        let path = progress_path(&self.inner.out);
        let (snapshot, force) = {
            let mut st = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut st);
            let snap = self.snapshot(&st);
            if self.inner.enabled {
                self.refresh_bar(&mut st, &snap);
                Self::maybe_plain(&mut st, &snap, self.inner.plain);
                let force = st.last_write.elapsed() >= Duration::from_secs(2);
                if force {
                    st.last_write = Instant::now();
                }
                (snap, force)
            } else {
                (snap, false)
            }
        };
        if force {
            self.write_state(&snapshot, &path);
        }
        self.emit(&snapshot);
    }

    pub fn inc(&self, n: u64) {
        self.update(|st| st.done = st.done.saturating_add(n));
    }

    pub fn add_frames(&self, n: u64) {
        self.update(|st| st.frames = st.frames.saturating_add(n));
    }

    pub fn add_failed(&self, n: u64) {
        self.update(|st| st.failed = st.failed.saturating_add(n));
    }

    pub fn finish(&self) {
        if self.inner.enabled {
            if let Some(bar) = &self.inner.bar {
                bar.finish_and_clear();
            }
            let _ = fs::remove_file(progress_path(&self.inner.out));
        }
        if self.inner.events.is_some() {
            let snapshot = {
                let st = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                self.snapshot(&st)
            };
            self.emit(&snapshot);
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Some(bar) = &self.bar {
            bar.finish_and_clear();
        }
        if self.enabled {
            let _ = fs::remove_file(progress_path(&self.out));
        }
    }
}

pub fn read_state(state: &Path) -> Option<serde_json::Value> {
    let text = fs::read_to_string(progress_path(state)).ok()?;
    serde_json::from_str(&text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_mode_writes_no_state() {
        let dir = std::env::temp_dir().join(format!(
            "sift-progress-{}-{}",
            std::process::id(),
            unix_secs()
        ));
        fs::create_dir_all(&dir).unwrap();
        let p = Progress::new("test", &dir, ProgressMode::Never);
        p.set_phase("x", 10, "files");
        p.inc(3);
        assert!(read_state(&dir).is_none());
        p.finish();
        let _ = fs::remove_dir_all(&dir);
    }

    fn test_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "sift-progress-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn always_mode_writes_and_removes_state() {
        let dir = test_dir("always");
        let p = Progress::new("embed", &dir, ProgressMode::Always);
        p.set_phase("embed", 100, "media");
        let st = read_state(&dir).expect("state exists");
        assert_eq!(st["command"], "embed");
        assert_eq!(st["phase"], "embed");
        assert_eq!(st["total"], 100);
        assert_eq!(st["unit"], "media");
        assert!(st["pid"].as_u64().is_some());
        p.inc(25);
        p.add_frames(7);
        p.add_failed(1);
        {
            let mem = p.inner.state.lock().unwrap();
            assert_eq!(mem.done, 25);
            assert_eq!(mem.frames, 7);
            assert_eq!(mem.failed, 1);
        }
        p.finish();
        assert!(read_state(&dir).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn events_emit_without_progress_file_and_keep_op_id() {
        let dir = test_dir("events");
        let cancel = CancelToken::new();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let p = Progress::events("scan", &dir, cancel, move |event| {
            sink.lock().unwrap().push(event);
        });
        p.set_phase("hash", 2, "files");
        p.inc(1);
        p.inc(1);
        p.finish();
        assert!(
            read_state(&dir).is_none(),
            "event service must not write state"
        );
        let events = seen.lock().unwrap();
        assert!(events.len() >= 4);
        let op_id = events[0].op_id.clone();
        assert!(!op_id.is_empty());
        assert!(events.iter().all(|e| e.op_id == op_id));
        assert_eq!(events[0].phase, "hash");
        assert_eq!(events[0].total, 2);
        assert_eq!(events[0].unit, "files");
        assert_eq!(events.last().unwrap().done, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancel_token_stops_check_cancel_with_typed_message() {
        let dir = test_dir("cancel");
        let cancel = CancelToken::new();
        let p = Progress::events("scan", &dir, cancel.clone(), |_| {});
        assert!(p.check_cancel().is_ok());
        cancel.cancel();
        assert!(p.is_cancelled());
        let err = p.check_cancel().unwrap_err().to_string();
        assert!(err.contains("cancelled"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn progress_throttles_state_writes_but_keeps_memory() {
        let dir = test_dir("throttle");
        let p = Progress::new("scan", &dir, ProgressMode::Always);
        p.set_phase("hash", 10, "files");
        for _ in 0..5 {
            p.inc(1);
        }
        let st = read_state(&dir).unwrap();
        assert_eq!(st["done"], 0, "throttled until 2s interval/force");
        assert_eq!(p.inner.state.lock().unwrap().done, 5);
        p.finish();
        let _ = fs::remove_dir_all(&dir);
    }
}
