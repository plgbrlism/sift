#![cfg(target_os = "linux")]

use anyhow::Result;
use directories::{ProjectDirs, UserDirs};
use gpui_kit::component::Theme;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Context, Entity, FontWeight, ImageCache, ImageCacheError,
    ImageCacheItem, IntoElement, ObjectFit, ParentElement, PathPromptOptions, Render, RenderImage,
    Resource, SharedString, Styled, Subscription, TitlebarOptions, Window, WindowBounds,
    WindowOptions, div, hash, img, px, relative, rgb, rgba, size, uniform_list,
};
use sift_core::error::ErrorCode;
use sift_core::progress::{CancelToken, Progress, ProgressEvent};
use sift_core::service::{CoreConfig, Engine, Overview};
use sift_core::timeline::Granularity;
use sift_gpui::model::{
    AppModel, ApplySummary, ConfirmAction, DedupSummary, GranularityChoice, HistorySummary, OpKind,
    OverviewSummary, PlanTab, ProgressUpdate, ReviewSummary, ScanSummary, Screen, TimelineSummary,
    UiError, UiPayload, UndoSummary,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use sift_gpui::design::{
    ERROR, ERROR_CONTAINER, GRID_GAP, HEADER_HEIGHT, ON_ERROR_CONTAINER, ON_PRIMARY_CONTAINER,
    ON_SURFACE, ON_SURFACE_VARIANT, OUTLINE_VARIANT, PRIMARY, PRIMARY_ACTIVE, PRIMARY_CONTAINER,
    PRIMARY_HOVER, RADIUS, ROW_HEIGHT, SECONDARY_CONTAINER, SIDEBAR_WIDTH, SUCCESS, SURFACE,
    SURFACE_CONTAINER, SURFACE_CONTAINER_HIGH, SURFACE_CONTAINER_LOW, SURFACE_CONTAINER_LOWEST,
    TAB_HEIGHT, TERTIARY, TILE_HEIGHT, WARNING,
};
use sift_gpui::library::{
    DEFAULT_LIMIT, Library, MediaFilter, MediaItem, filtered_indices, filtered_indices_query,
    grid_columns, grid_rows, scan_media,
};

const IMAGE_CACHE_ITEMS: usize = 48;
const DEDUP_KINDS: [&str; 5] = ["exact", "creation", "resized", "similar", "video"];

enum WorkerCmd {
    Open,
    Refresh,
    Scan {
        root: PathBuf,
        cancel: CancelToken,
    },
    Dates {
        granularity: GranularityChoice,
        apply: bool,
        cancel: CancelToken,
    },
    PlanDedup {
        cancel: CancelToken,
    },
    ApplyDedup {
        cancel: CancelToken,
    },
    Review {
        cancel: CancelToken,
    },
    Undo {
        cancel: CancelToken,
    },
}

enum WorkerMsg {
    Opened {
        recovery: Option<String>,
    },
    OpenFailed(UiError),
    Progress(ProgressUpdate),
    Finished {
        op: OpKind,
        result: Result<UiPayload, UiError>,
    },
    Sync {
        overview: OverviewSummary,
        history: Vec<HistorySummary>,
    },
}

fn to_ui_error(message: &str) -> UiError {
    UiError::new(ErrorCode::classify(message).as_str(), message)
}

fn recovery_note(recovery: &sift_core::apply::ReconcileReport) -> Option<String> {
    let total = recovery.adopted + recovery.failed + recovery.tmp_removed;
    if total == 0 {
        return None;
    }
    Some(format!(
        "startup recovery: {} adopted, {} failed, {} temp files removed",
        recovery.adopted, recovery.failed, recovery.tmp_removed
    ))
}

fn to_overview(overview: Overview) -> OverviewSummary {
    OverviewSummary {
        files: overview.files,
        images: overview.images,
        videos: overview.videos,
        unique_hashes: overview.unique_hashes,
        media_hashes: overview.media_hashes,
        roots: overview.roots,
        dedup_groups: overview.dedup_groups,
        dedup_copies: overview.dedup_copies,
        dedup_review_groups: overview.dedup_review_groups,
        dedup_bytes_reclaimable: overview.dedup_bytes_reclaimable,
        dates_files: overview.dates_files,
        dates_dated: overview.dates_dated,
        dates_undated: overview.dates_undated,
        history_entries: overview.history_entries,
    }
}

fn to_history(entry: sift_core::catalog::HistoryEntry) -> HistorySummary {
    HistorySummary {
        id: entry.id,
        ts: entry.ts,
        op: entry.op,
        kind: entry.kind,
        status: entry.status,
        src: entry.src,
        dst: entry.dst,
        hash: entry.hash,
    }
}

fn send_sync(engine: &Engine, tx: &Sender<WorkerMsg>) {
    if let (Ok(overview), Ok(history)) = (engine.overview(), engine.history()) {
        let _ = tx.send(WorkerMsg::Sync {
            overview: to_overview(overview),
            history: history.into_iter().map(to_history).collect(),
        });
    }
}

fn run_op<F>(engine: &mut Engine, tx: &Sender<WorkerMsg>, op: OpKind, cancel: CancelToken, run: F)
where
    F: FnOnce(&mut Engine, &Progress) -> Result<UiPayload>,
{
    let label = op.label().to_string();
    let data_dir = engine.config().data_dir.clone();
    let progress_tx = tx.clone();
    let progress = Progress::events(&label, &data_dir, cancel, move |event: ProgressEvent| {
        let _ = progress_tx.send(WorkerMsg::Progress(ProgressUpdate {
            op,
            phase: event.phase,
            done: event.done,
            total: event.total,
            unit: event.unit,
            message: event.message,
        }));
    });
    let result = run(engine, &progress);
    progress.finish();
    let result = match result {
        Ok(payload) => Ok(payload),
        Err(err) => Err(to_ui_error(&format!("{err:#}"))),
    };
    let _ = tx.send(WorkerMsg::Finished { op, result });
}

fn handle_cmd(engine: &mut Engine, tx: &Sender<WorkerMsg>, cmd: WorkerCmd) {
    match cmd {
        WorkerCmd::Open | WorkerCmd::Refresh => send_sync(engine, tx),
        WorkerCmd::Scan { root, cancel } => {
            run_op(engine, tx, OpKind::Scan, cancel, |engine, progress| {
                let outcome = engine.scan(std::slice::from_ref(&root), progress)?;
                Ok(UiPayload::Scanned(ScanSummary {
                    files_found: outcome.report.files_found,
                    images: outcome.report.images,
                    videos: outcome.report.videos,
                    hashed: outcome.report.hashed,
                    reused: outcome.report.reused,
                    hardlinked: outcome.report.hardlinked,
                    skipped_unsupported: outcome.report.skipped_unsupported,
                    errors: outcome.errors.len(),
                }))
            })
        }
        WorkerCmd::Dates {
            granularity,
            apply,
            cancel,
        } => run_op(
            engine,
            tx,
            if apply {
                OpKind::ApplyDates
            } else {
                OpKind::PlanDates
            },
            cancel,
            |engine, progress| {
                let report = engine.dates(map_granularity(granularity), apply, progress)?;
                Ok(UiPayload::Dates(TimelineSummary {
                    applied: report.applied,
                    total_files: report.total_files,
                    dated: report.dated,
                    undated: report.undated,
                    groups: report.groups.len(),
                    placed: report.placed,
                    copied: report.copied,
                    hardlinked: report.hardlinked,
                    skipped: report.skipped,
                    skipped_dedup: report.skipped_dedup,
                    errors: report.errors.len(),
                }))
            },
        ),
        WorkerCmd::PlanDedup { cancel } => {
            run_op(engine, tx, OpKind::PlanDedup, cancel, |engine, progress| {
                let kinds: Vec<String> = DEDUP_KINDS.iter().map(|s| s.to_string()).collect();
                let plan = engine.plan_dedup(&kinds, progress)?;
                Ok(UiPayload::DedupPlanned(DedupSummary {
                    groups: plan.groups.len(),
                    copies: plan.copies,
                    bytes_reclaimable: plan.bytes_reclaimable,
                    review_groups: plan.groups.iter().filter(|g| g.review_only).count(),
                    errors: plan.errors.len(),
                }))
            })
        }
        WorkerCmd::ApplyDedup { cancel } => run_op(
            engine,
            tx,
            OpKind::ApplyDedup,
            cancel,
            |engine, progress| {
                let report = engine.apply_dedup(None, progress)?;
                Ok(UiPayload::DedupApplied(ApplySummary {
                    groups: report.groups,
                    placed: report.placed,
                    skipped: report.skipped,
                    conflicts: report.conflicts,
                    hardlinked: report.hardlinked,
                    copied: report.copied,
                    bytes: report.bytes,
                    errors: report.errors.len(),
                }))
            },
        ),
        WorkerCmd::Review { cancel } => {
            run_op(engine, tx, OpKind::Review, cancel, |engine, progress| {
                let report = engine.review(None, progress)?;
                Ok(UiPayload::Reviewed(ReviewSummary {
                    groups: report.groups,
                    copies: report.copies,
                    thumbs_ok: report.thumbs_ok,
                    thumbs_missing: report.thumbs_missing,
                    html: report.html,
                    decisions_path: report.decisions_path,
                }))
            })
        }
        WorkerCmd::Undo { cancel } => {
            run_op(engine, tx, OpKind::Undo, cancel, |engine, progress| {
                let report = engine.undo(progress)?;
                Ok(UiPayload::Undone(UndoSummary {
                    removed: report.removed,
                    restored: report.restored,
                    skipped: report.skipped,
                    errors: report.errors.len(),
                    elapsed_ms: report.elapsed_ms,
                }))
            })
        }
    }
}

fn spawn_worker(config: CoreConfig, tx: Sender<WorkerMsg>) -> Sender<WorkerCmd> {
    let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCmd>();
    std::thread::spawn(move || {
        let mut engine: Option<Engine> = None;
        while let Ok(cmd) = cmd_rx.recv() {
            match cmd {
                WorkerCmd::Open => match Engine::open(config.clone()) {
                    Ok(opened) => {
                        let _ = tx.send(WorkerMsg::Opened {
                            recovery: recovery_note(opened.recovery()),
                        });
                        send_sync(&opened, &tx);
                        engine = Some(opened);
                    }
                    Err(err) => {
                        let _ = tx.send(WorkerMsg::OpenFailed(to_ui_error(&format!("{err:#}"))));
                    }
                },
                other => match engine.as_mut() {
                    Some(open) => {
                        handle_cmd(open, &tx, other);
                        send_sync(open, &tx);
                    }
                    None => {
                        let _ = tx.send(WorkerMsg::OpenFailed(UiError::new(
                            "engine",
                            "engine is not open",
                        )));
                    }
                },
            }
        }
    });
    cmd_tx
}

fn map_granularity(choice: GranularityChoice) -> Granularity {
    match choice {
        GranularityChoice::Year => Granularity::Year,
        GranularityChoice::Month => Granularity::Month,
        GranularityChoice::Week => Granularity::Week,
    }
}

struct LruImageCache {
    max_items: usize,
    usages: Vec<u64>,
    cache: HashMap<u64, ImageCacheItem>,
}

impl LruImageCache {
    fn new(max_items: usize, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| {
            for (_, item) in std::mem::take(&mut this.cache) {
                if let Some(Ok(image)) = item.get() {
                    cx.drop_image(image, None);
                }
            }
        })
        .detach();
        Self {
            max_items,
            usages: Vec::with_capacity(max_items),
            cache: HashMap::with_capacity(max_items),
        }
    }
}

impl ImageCache for LruImageCache {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let key = hash(resource);
        if let Some(item) = self.cache.get_mut(&key) {
            if let Some(index) = self.usages.iter().position(|usage| *usage == key) {
                self.usages.remove(index);
            }
            self.usages.insert(0, key);
            return item.use_image(window);
        }
        if self.usages.len() >= self.max_items {
            let oldest = self.usages.pop().unwrap_or_default();
            if let Some(image) = self.cache.remove(&oldest)
                && let Some(Ok(image)) = image.get()
            {
                cx.drop_image(image, Some(window));
            }
        }
        let item = ImageCacheItem::new(resource, cx);
        let result = item.use_image(window);
        self.cache.insert(key, item);
        self.usages.insert(0, key);
        result
    }
}

static UI_FONT: OnceLock<String> = OnceLock::new();

fn font_installed(name: &str) -> bool {
    Command::new("fc-match")
        .args(["-f", "%{family}", name])
        .output()
        .ok()
        .is_some_and(|out| {
            String::from_utf8_lossy(&out.stdout)
                .split(',')
                .any(|part| part.trim().eq_ignore_ascii_case(name))
        })
}

fn ui_font() -> &'static str {
    UI_FONT
        .get_or_init(|| {
            for name in ["Product Sans", "Google Sans", "Roboto"] {
                if font_installed(name) {
                    return name.to_string();
                }
            }
            ".SystemUIFont".into()
        })
        .as_str()
}

pub fn install_theme(cx: &mut App) {
    Theme::update(cx, |theme| {
        theme.font_family = ui_font().to_string().into();
        theme.font_size = px(14.);
        theme.radius = px(RADIUS);
        theme.radius_lg = px(RADIUS);
        theme.focus_ring = false;
        theme.colors.primary = rgb(PRIMARY).into();
        theme.colors.primary_active = rgb(PRIMARY_ACTIVE).into();
        theme.colors.primary_hover = rgb(PRIMARY_HOVER).into();
        theme.colors.primary_foreground = rgb(0xFFFFFF).into();
        theme.colors.secondary = rgb(SECONDARY_CONTAINER).into();
        theme.colors.secondary_active = rgb(PRIMARY_CONTAINER).into();
        theme.colors.secondary_hover = rgb(PRIMARY_CONTAINER).into();
        theme.colors.secondary_foreground = rgb(ON_PRIMARY_CONTAINER).into();
        theme.colors.background = rgb(SURFACE).into();
        theme.colors.foreground = rgb(ON_SURFACE).into();
        theme.colors.border = rgb(OUTLINE_VARIANT).into();
        theme.colors.muted = rgb(SURFACE_CONTAINER).into();
        theme.colors.muted_foreground = rgb(ON_SURFACE_VARIANT).into();
        theme.colors.accent = rgb(PRIMARY_CONTAINER).into();
        theme.colors.accent_foreground = rgb(ON_PRIMARY_CONTAINER).into();
        theme.colors.danger = rgb(ERROR).into();
        theme.colors.danger_active = rgb(ERROR).into();
        theme.colors.danger_hover = rgb(ERROR_CONTAINER).into();
        theme.colors.danger_foreground = rgb(0xFFFFFF).into();
        theme.colors.ring = rgb(PRIMARY).into();
        theme.colors.caret = rgb(PRIMARY).into();
        theme.colors.popover = rgb(SURFACE_CONTAINER_LOWEST).into();
        theme.colors.popover_foreground = rgb(ON_SURFACE).into();
        theme.colors.list = rgb(SURFACE_CONTAINER_LOWEST).into();
        theme.colors.list_hover = rgb(SURFACE_CONTAINER_LOW).into();
        theme.colors.list_active = rgb(SURFACE_CONTAINER).into();
        theme.colors.input = rgb(OUTLINE_VARIANT).into();
    });
}

#[derive(Clone, Copy)]
enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
    DangerOutline,
}

fn action_button(
    id: &'static str,
    label: &'static str,
    kind: ButtonKind,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .h(px(36.))
        .px(px(12.))
        .rounded(px(RADIUS))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .when(matches!(kind, ButtonKind::Primary), |button| {
            button
                .bg(rgb(PRIMARY))
                .text_color(rgb(0xFFFFFF))
                .hover(|style| style.bg(rgb(PRIMARY_HOVER)))
        })
        .when(matches!(kind, ButtonKind::Secondary), |button| {
            button
                .bg(rgb(SURFACE_CONTAINER_LOWEST))
                .text_color(rgb(ON_SURFACE))
                .border_1()
                .border_color(rgb(OUTLINE_VARIANT))
                .hover(|style| style.bg(rgb(SURFACE_CONTAINER_HIGH)))
        })
        .when(matches!(kind, ButtonKind::Ghost), |button| {
            button
                .bg(rgb(SURFACE))
                .text_color(rgb(PRIMARY))
                .hover(|style| style.bg(rgb(PRIMARY_CONTAINER)))
        })
        .when(matches!(kind, ButtonKind::Danger), |button| {
            button
                .bg(rgb(ERROR))
                .text_color(rgb(0xFFFFFF))
                .hover(|style| style.bg(rgb(0x9B1515)))
        })
        .when(matches!(kind, ButtonKind::DangerOutline), |button| {
            button
                .bg(rgb(SURFACE_CONTAINER_LOWEST))
                .text_color(rgb(ERROR))
                .border_1()
                .border_color(rgb(ERROR))
                .hover(|style| style.bg(rgb(ERROR_CONTAINER)))
        })
        .child(label)
}

fn section_card() -> gpui_kit::Div {
    div()
        .w_full()
        .bg(rgb(SURFACE_CONTAINER_LOWEST))
        .border_1()
        .border_color(rgb(OUTLINE_VARIANT))
        .rounded(px(RADIUS))
        .shadow_sm()
        .p(px(20.))
}

fn metric(label: &'static str, value: String) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .min_w(px(120.))
        .child(
            div()
                .text_size(px(12.))
                .text_color(rgb(ON_SURFACE_VARIANT))
                .child(label),
        )
        .child(
            div()
                .text_size(px(22.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(ON_SURFACE))
                .child(value),
        )
}

fn helper_text(text: impl Into<SharedString>) -> impl IntoElement {
    div()
        .text_size(px(13.))
        .text_color(rgb(ON_SURFACE_VARIANT))
        .child(text.into())
}

fn section_heading(text: &'static str) -> impl IntoElement {
    div()
        .text_size(px(15.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(ON_SURFACE))
        .child(text)
}

fn human_bytes(bytes: i64) -> String {
    let bytes = bytes.max(0) as f64;
    if bytes >= 1_073_741_824.0 {
        format!("{:.1} GB", bytes / 1_073_741_824.0)
    } else if bytes >= 1_048_576.0 {
        format!("{:.1} MB", bytes / 1_048_576.0)
    } else if bytes >= 1024.0 {
        format!("{:.1} KB", bytes / 1024.0)
    } else {
        format!("{} B", bytes as i64)
    }
}

fn action_label(op: &str) -> String {
    if op.starts_with("move:dates:") {
        "Move to dated folder".into()
    } else if op.starts_with("move:staging:") {
        "Move duplicate to staging".into()
    } else if op == "undo:move" {
        "Restore moved file".into()
    } else if op == "undo" {
        "Undo".into()
    } else if op.starts_with("clean:") {
        "Move to trash".into()
    } else if op.starts_with("organize:") {
        "Organize".into()
    } else if op.starts_with("cluster:") {
        "Copy to cluster".into()
    } else if op.starts_with("quarantine:") {
        "Move to quarantine".into()
    } else {
        "File action".into()
    }
}

fn status_label(status: &str) -> (&'static str, u32) {
    match status {
        "ok" => ("Done", SUCCESS),
        "failed" => ("Failed", ERROR),
        "restored" => ("Restored", TERTIARY),
        _ => ("Pending", WARNING),
    }
}

fn modal_overlay(content: impl IntoElement) -> impl IntoElement {
    div()
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .w_full()
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x00000066))
        .child(
            div()
                .w(px(460.))
                .max_w(relative(0.9))
                .bg(rgb(SURFACE_CONTAINER_LOWEST))
                .border_1()
                .border_color(rgb(OUTLINE_VARIANT))
                .rounded(px(RADIUS))
                .shadow_lg()
                .p(px(24.))
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(content),
        )
}

pub struct GalleryApp {
    model: AppModel,
    cmd_tx: Sender<WorkerCmd>,
    active_cancel: Option<CancelToken>,
    items: Rc<Vec<MediaItem>>,
    total_found: usize,
    filter: MediaFilter,
    filtered: Rc<Vec<usize>>,
    selected: Option<usize>,
    cache: Entity<LruImageCache>,
    search_input: Entity<InputState>,
    _search_sub: Subscription,
}

impl GalleryApp {
    pub fn new(
        config: CoreConfig,
        library: Library,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let model = AppModel::new(
            library.root.clone(),
            config.out_dir.clone(),
            config.data_dir.clone(),
            config.cache_dir.clone(),
        );
        let (msg_tx, msg_rx) = mpsc::channel::<WorkerMsg>();
        let cmd_tx = spawn_worker(config, msg_tx);
        let _ = cmd_tx.send(WorkerCmd::Open);
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Search files"));
        let search_sub = cx.subscribe(&search_input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.recompute_filtered(cx);
                cx.notify();
            }
        });
        let filtered = Rc::new(filtered_indices(&library.items, MediaFilter::All));
        let cache = cx.new(|cx| LruImageCache::new(IMAGE_CACHE_ITEMS, cx));
        let app = Self {
            model,
            cmd_tx,
            active_cancel: None,
            items: Rc::new(library.items),
            total_found: library.total_found,
            filter: MediaFilter::All,
            filtered,
            selected: None,
            cache,
            search_input,
            _search_sub: search_sub,
        };
        cx.spawn(async move |this, cx| {
            let mut alive = true;
            while alive {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
                loop {
                    match msg_rx.try_recv() {
                        Ok(msg) => {
                            if this
                                .update(cx, |app, cx| {
                                    app.handle_msg(msg);
                                    cx.notify();
                                })
                                .is_err()
                            {
                                alive = false;
                                break;
                            }
                        }
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            alive = false;
                            break;
                        }
                    }
                }
            }
        })
        .detach();
        app
    }

    fn handle_msg(&mut self, msg: WorkerMsg) {
        match msg {
            WorkerMsg::Opened { recovery } => self.model.engine_opened(recovery),
            WorkerMsg::OpenFailed(err) => self.model.engine_failed(err),
            WorkerMsg::Progress(update) => self.model.on_progress(update),
            WorkerMsg::Finished { op, result } => {
                self.active_cancel = None;
                self.model.finish_op(op, result);
            }
            WorkerMsg::Sync { overview, history } => self.model.apply_sync(overview, history),
        }
    }

    fn open_engine(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.model.clear_error();
        let _ = self.cmd_tx.send(WorkerCmd::Open);
        cx.notify();
    }

    fn start_op(
        &mut self,
        op: OpKind,
        build: impl FnOnce(CancelToken) -> WorkerCmd,
        cx: &mut Context<Self>,
    ) {
        if !self.model.begin_op(op) {
            return;
        }
        let cancel = CancelToken::new();
        self.active_cancel = Some(cancel.clone());
        if self.cmd_tx.send(build(cancel)).is_err() {
            self.active_cancel = None;
            self.model
                .finish_op(op, Err(UiError::new("worker", "The worker stopped.")));
        }
        cx.notify();
    }

    fn scan(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let root = self.model.root.clone();
        self.start_op(
            OpKind::Scan,
            move |cancel| WorkerCmd::Scan { root, cancel },
            cx,
        );
    }

    fn plan_dates(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let granularity = self.model.granularity;
        self.start_op(
            OpKind::PlanDates,
            move |cancel| WorkerCmd::Dates {
                granularity,
                apply: false,
                cancel,
            },
            cx,
        );
    }

    fn plan_dedup(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.start_op(
            OpKind::PlanDedup,
            move |cancel| WorkerCmd::PlanDedup { cancel },
            cx,
        );
    }

    fn generate_review(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.start_op(
            OpKind::Review,
            move |cancel| WorkerCmd::Review { cancel },
            cx,
        );
    }

    fn refresh_worker(&mut self, _: &ClickEvent, _: &mut Window, _: &mut Context<Self>) {
        let _ = self.cmd_tx.send(WorkerCmd::Refresh);
    }

    fn ask_confirm(
        &mut self,
        action: ConfirmAction,
        _: &ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.model.request_confirm(action);
        cx.notify();
    }

    fn cancel_confirm(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.model.clear_confirm();
        cx.notify();
    }

    fn confirm_action(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(action) = self.model.confirm else {
            return;
        };
        self.model.clear_confirm();
        let granularity = self.model.granularity;
        match action {
            ConfirmAction::ApplyDates => self.start_op(
                OpKind::ApplyDates,
                move |cancel| WorkerCmd::Dates {
                    granularity,
                    apply: true,
                    cancel,
                },
                cx,
            ),
            ConfirmAction::ApplyDedup => self.start_op(
                OpKind::ApplyDedup,
                move |cancel| WorkerCmd::ApplyDedup { cancel },
                cx,
            ),
            ConfirmAction::Undo => {
                self.start_op(OpKind::Undo, move |cancel| WorkerCmd::Undo { cancel }, cx)
            }
        }
    }

    fn cancel_active(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(token) = &self.active_cancel {
            token.cancel();
        }
        cx.notify();
    }

    fn dismiss_error(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.model.clear_error();
        cx.notify();
    }

    fn set_plan_tab(&mut self, tab: PlanTab, cx: &mut Context<Self>) {
        self.model.set_plan_tab(tab);
        cx.notify();
    }

    fn set_granularity(&mut self, granularity: GranularityChoice, cx: &mut Context<Self>) {
        self.model.set_granularity(granularity);
        cx.notify();
    }

    fn recompute_filtered(&mut self, cx: &Context<Self>) {
        let query = self.search_input.read(cx).value();
        self.filtered = Rc::new(filtered_indices_query(
            &self.items,
            self.filter,
            query.as_ref(),
        ));
    }

    fn set_filter(&mut self, filter: MediaFilter, cx: &mut Context<Self>) {
        if self.filter == filter {
            return;
        }
        self.filter = filter;
        self.recompute_filtered(cx);
        cx.notify();
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.selected != Some(index) {
            self.selected = Some(index);
            cx.notify();
        }
    }

    fn apply_library(&mut self, library: Library, cx: &mut Context<Self>) {
        self.total_found = library.total_found;
        self.items = Rc::new(library.items);
        self.selected = None;
        self.recompute_filtered(cx);
    }

    fn reload_library(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        match scan_media(&self.model.root, DEFAULT_LIMIT) {
            Ok(library) => self.apply_library(library, cx),
            Err(err) => self.model.error = Some(to_ui_error(&err)),
        }
        cx.notify();
    }

    fn open_picker(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose a photo folder".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = receiver.await
                && let Some(root) = paths.pop()
                && let Ok(library) = scan_media(&root, DEFAULT_LIMIT)
            {
                let _ = this.update(cx, |app, cx| {
                    app.model.set_root(root);
                    app.apply_library(library, cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .bg(rgb(SURFACE_CONTAINER_LOW))
            .border_r_1()
            .border_color(rgb(OUTLINE_VARIANT))
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(HEADER_HEIGHT))
                    .px(px(20.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .size(px(28.))
                            .rounded(px(RADIUS))
                            .bg(rgb(PRIMARY))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(15.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(0xFFFFFF))
                            .child("s"),
                    )
                    .child(
                        div()
                            .text_size(px(18.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(ON_SURFACE))
                            .child("sift"),
                    ),
            )
            .child(
                div()
                    .px(px(12.))
                    .pt(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .children(Screen::ALL.into_iter().enumerate().map(|(index, screen)| {
                        let active = self.model.screen == screen;
                        div()
                            .id(("nav", index))
                            .h(px(40.))
                            .px(px(12.))
                            .rounded(px(RADIUS))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .text_size(px(14.))
                            .font_weight(if active {
                                FontWeight::MEDIUM
                            } else {
                                FontWeight::NORMAL
                            })
                            .when(active, |item| {
                                item.bg(rgb(PRIMARY_CONTAINER))
                                    .text_color(rgb(ON_PRIMARY_CONTAINER))
                            })
                            .when(!active, |item| {
                                item.text_color(rgb(ON_SURFACE_VARIANT)).hover(|style| {
                                    style
                                        .bg(rgb(SURFACE_CONTAINER_HIGH))
                                        .text_color(rgb(ON_SURFACE))
                                })
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.model.navigate(screen);
                                cx.notify();
                            }))
                            .child(screen.label())
                    })),
            )
    }

    fn render_header(&self) -> impl IntoElement {
        div()
            .h(px(HEADER_HEIGHT))
            .w_full()
            .px(px(24.))
            .flex()
            .items_center()
            .bg(rgb(SURFACE))
            .border_b_1()
            .border_color(rgb(OUTLINE_VARIANT))
            .child(
                div()
                    .text_size(px(22.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(ON_SURFACE))
                    .child(self.model.screen.label()),
            )
    }

    fn render_banners(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut col = div().flex().flex_col();
        if let Some(err) = &self.model.error {
            col = col.child(
                div()
                    .px(px(24.))
                    .py(px(10.))
                    .bg(rgb(ERROR_CONTAINER))
                    .text_color(rgb(ON_ERROR_CONTAINER))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(div().text_size(px(13.)).child(err.message.clone()))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(ERROR))
                                    .child(err.code.clone()),
                            ),
                    )
                    .child(
                        action_button("dismiss-error", "Dismiss", ButtonKind::Ghost)
                            .on_click(cx.listener(Self::dismiss_error)),
                    ),
            );
        }
        if let Some(result) = &self.model.last_result {
            col = col.child(
                div()
                    .px(px(24.))
                    .py(px(8.))
                    .bg(rgb(SURFACE_CONTAINER_LOW))
                    .text_size(px(12.))
                    .text_color(rgb(ON_SURFACE_VARIANT))
                    .child(result.clone()),
            );
        }
        if let Some(note) = &self.model.recovery_note {
            col = col.child(
                div()
                    .px(px(24.))
                    .py(px(8.))
                    .text_size(px(12.))
                    .text_color(rgb(ON_SURFACE_VARIANT))
                    .child(note.clone()),
            );
        }
        col.into_any_element()
    }

    fn render_gate(&self, cx: &mut Context<Self>) -> AnyElement {
        let (title, message) = match &self.model.error {
            Some(err) => (
                if err.code == "catalog_busy" {
                    "This data folder is busy"
                } else {
                    "Cannot open the data folder"
                },
                err.message.clone(),
            ),
            None => ("Opening data folder", "Please wait.".into()),
        };
        let mut card = div()
            .max_w(px(480.))
            .bg(rgb(SURFACE_CONTAINER_LOWEST))
            .border_1()
            .border_color(rgb(OUTLINE_VARIANT))
            .rounded(px(RADIUS))
            .shadow_md()
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .text_size(px(18.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(ON_SURFACE))
                    .child(title),
            )
            .child(helper_text(message));
        if self.model.error.is_some() {
            card = card.child(
                div().pt(px(4.)).child(
                    action_button("retry-open", "Retry", ButtonKind::Primary)
                        .on_click(cx.listener(Self::open_engine)),
                ),
            );
        }
        div()
            .flex_1()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.))
            .child(card)
            .into_any_element()
    }

    fn render_library(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let available_width = window.viewport_size().width.as_f32() - SIDEBAR_WIDTH;
        let columns = grid_columns(available_width);
        let rows = grid_rows(self.filtered.len(), columns);
        let view = cx.entity();
        let items = self.items.clone();
        let filtered = self.filtered.clone();
        let cache = self.cache.clone();
        let selected = self.selected;
        let filter_tabs = div().flex().items_center().gap(px(4.)).children(
            MediaFilter::ALL
                .into_iter()
                .enumerate()
                .map(|(index, filter)| {
                    let active = self.filter == filter;
                    action_button(
                        ["filter-all", "filter-jpg", "filter-png", "filter-webp"][index],
                        filter.label(),
                        if active {
                            ButtonKind::Primary
                        } else {
                            ButtonKind::Ghost
                        },
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.set_filter(filter, cx)))
                }),
        );
        let toolbar = div()
            .h(px(56.))
            .w_full()
            .px(px(24.))
            .flex()
            .items_center()
            .gap(px(12.))
            .border_b_1()
            .border_color(rgb(OUTLINE_VARIANT))
            .child(Input::new(&self.search_input).w(px(240.)))
            .child(filter_tabs)
            .child(div().flex_1())
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(ON_SURFACE_VARIANT))
                    .child(format!(
                        "{} of {} images",
                        self.filtered.len(),
                        self.total_found
                    )),
            )
            .child(
                action_button("choose-root", "Choose folder", ButtonKind::Secondary)
                    .on_click(cx.listener(Self::open_picker)),
            )
            .child(
                action_button("rescan-library", "Rescan", ButtonKind::Ghost)
                    .on_click(cx.listener(Self::reload_library)),
            );
        let mut body = div()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .flex()
            .flex_col()
            .child(toolbar);
        if rows == 0 {
            body = body.child(
                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(24.))
                    .child(
                        div()
                            .max_w(px(420.))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(ON_SURFACE))
                                    .child("No images to show"),
                            )
                            .child(helper_text("Choose another folder or clear the search.")),
                    ),
            );
        } else {
            body = body.child(
                div().flex_1().min_h(px(0.)).w_full().child(
                    uniform_list("media-grid", rows, move |range, _window, _cx| {
                        range
                            .map(|row_index| {
                                let mut cells: Vec<AnyElement> = Vec::with_capacity(columns);
                                for column in 0..columns {
                                    let position = row_index * columns + column;
                                    if let Some(&item_index) = filtered.get(position) {
                                        if let Some(item) = items.get(item_index) {
                                            cells.push(
                                                div()
                                                    .flex_1()
                                                    .h_full()
                                                    .child(render_tile(
                                                        item.clone(),
                                                        item_index,
                                                        cache.clone(),
                                                        selected == Some(item_index),
                                                        view.clone(),
                                                    ))
                                                    .into_any_element(),
                                            );
                                        }
                                    } else {
                                        cells.push(div().flex_1().into_any_element());
                                    }
                                }
                                div()
                                    .h(px(ROW_HEIGHT))
                                    .w_full()
                                    .flex()
                                    .gap(px(GRID_GAP))
                                    .px(px(24.))
                                    .pb(px(GRID_GAP))
                                    .children(cells)
                                    .into_any_element()
                            })
                            .collect()
                    })
                    .h_full()
                    .w_full(),
                ),
            );
        }
        let detail = match selected {
            Some(index) => self
                .items
                .get(index)
                .map(|item| item.path.display().to_string())
                .unwrap_or_default(),
            None => format!("Folder: {}", self.model.root.display()),
        };
        body.child(
            div()
                .h(px(40.))
                .w_full()
                .px(px(24.))
                .flex()
                .items_center()
                .border_t_1()
                .border_color(rgb(OUTLINE_VARIANT))
                .bg(rgb(SURFACE_CONTAINER_LOW))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .pr(px(16.))
                        .text_size(px(12.))
                        .text_color(rgb(ON_SURFACE_VARIANT))
                        .child(detail),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(ON_SURFACE_VARIANT))
                        .child(format!("{columns} columns")),
                ),
        )
        .into_any_element()
    }

    fn render_overview(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let overview = self.model.overview.clone();
        let mut content = div()
            .id("overview-scroll")
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_y_scroll()
            .px(px(24.))
            .py(px(20.))
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .child(helper_text("Local photo library summary."))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                action_button("scan-root", "Scan folder", ButtonKind::Primary)
                                    .on_click(cx.listener(Self::scan)),
                            )
                            .child(
                                action_button(
                                    "overview-choose",
                                    "Choose folder",
                                    ButtonKind::Secondary,
                                )
                                .on_click(cx.listener(Self::open_picker)),
                            )
                            .child(
                                action_button("refresh-overview", "Refresh", ButtonKind::Ghost)
                                    .on_click(cx.listener(Self::refresh_worker)),
                            ),
                    ),
            )
            .child(
                section_card()
                    .flex()
                    .items_center()
                    .gap(px(40.))
                    .flex_wrap()
                    .child(metric(
                        "Files",
                        overview
                            .as_ref()
                            .map(|o| o.files.to_string())
                            .unwrap_or_else(|| "0".into()),
                    ))
                    .child(metric(
                        "Images",
                        overview
                            .as_ref()
                            .map(|o| o.images.to_string())
                            .unwrap_or_else(|| "0".into()),
                    ))
                    .child(metric(
                        "Videos",
                        overview
                            .as_ref()
                            .map(|o| o.videos.to_string())
                            .unwrap_or_else(|| "0".into()),
                    ))
                    .child(metric(
                        "Unique hashes",
                        overview
                            .as_ref()
                            .map(|o| o.unique_hashes.to_string())
                            .unwrap_or_else(|| "0".into()),
                    ))
                    .child(metric(
                        "History",
                        overview
                            .as_ref()
                            .map(|o| o.history_entries.to_string())
                            .unwrap_or_else(|| "0".into()),
                    )),
            );
        if let Some(o) = overview.clone() {
            content = content.child(
                div()
                    .flex()
                    .gap(px(32.))
                    .flex_wrap()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(260.))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(section_heading("Duplicates"))
                            .when(o.dedup_groups == 0, |section| {
                                section.child(helper_text("No duplicate plan yet."))
                            })
                            .when(o.dedup_groups > 0, |section| {
                                section
                                    .child(helper_text(format!(
                                        "{} groups · {} copies to stage · {} review only",
                                        o.dedup_groups, o.dedup_copies, o.dedup_review_groups
                                    )))
                                    .child(helper_text(format!(
                                        "Reclaimable: {}",
                                        human_bytes(o.dedup_bytes_reclaimable)
                                    )))
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(260.))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(section_heading("Date sort"))
                            .when(o.dates_files == 0, |section| {
                                section.child(helper_text("No date plan yet."))
                            })
                            .when(o.dates_files > 0, |section| {
                                section.child(helper_text(format!(
                                    "{} files · {} dated · {} undated",
                                    o.dates_files, o.dates_dated, o.dates_undated
                                )))
                            }),
                    ),
            );
            content = content.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(section_heading("Folders"))
                    .when(o.roots.is_empty(), |section| {
                        section.child(helper_text("No folder has been scanned yet."))
                    })
                    .children(o.roots.iter().map(|(id, path)| {
                        div()
                            .flex()
                            .gap(px(12.))
                            .text_size(px(13.))
                            .child(
                                div()
                                    .w(px(140.))
                                    .truncate()
                                    .text_color(rgb(ON_SURFACE_VARIANT))
                                    .child(id.clone()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .text_color(rgb(ON_SURFACE))
                                    .child(path.clone()),
                            )
                            .into_any_element()
                    })),
            );
        }
        if let Some(scan) = &self.model.scan {
            content = content.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(section_heading("Last scan"))
                    .child(helper_text(format!(
                        "{} media · {} images · {} videos · {} hashed · {} reused · {} errors",
                        scan.files_found,
                        scan.images,
                        scan.videos,
                        scan.hashed,
                        scan.reused,
                        scan.errors
                    ))),
            );
        }
        content.into_any_element()
    }

    fn render_plan(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let tabs = div()
            .h(px(TAB_HEIGHT))
            .w_full()
            .px(px(24.))
            .flex()
            .items_center()
            .gap(px(4.))
            .border_b_1()
            .border_color(rgb(OUTLINE_VARIANT))
            .children(PlanTab::ALL.into_iter().enumerate().map(|(index, tab)| {
                let active = self.model.plan_tab == tab;
                div()
                    .id(("plan-tab", index))
                    .h_full()
                    .px(px(14.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .border_b_2()
                    .when(active, |element| element.border_color(rgb(PRIMARY)))
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if active {
                        rgb(PRIMARY)
                    } else {
                        rgb(ON_SURFACE_VARIANT)
                    })
                    .hover(|style| style.text_color(rgb(ON_SURFACE)))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_plan_tab(tab, cx)))
                    .child(tab.label())
            }));
        let body: AnyElement = match self.model.plan_tab {
            PlanTab::Dates => self.render_dates_tab(cx).into_any_element(),
            PlanTab::Duplicates => self.render_dedup_tab(cx).into_any_element(),
            PlanTab::Review => self.render_review_tab(cx).into_any_element(),
        };
        div()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .flex()
            .flex_col()
            .child(tabs)
            .child(body)
            .into_any_element()
    }

    fn render_dates_tab(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut content = div()
            .id("plan-dates-scroll")
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_y_scroll()
            .px(px(24.))
            .py(px(20.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(helper_text(
                "Group files by capture date. Plans do not move files. Apply asks for confirmation.",
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        action_button("plan-dates", "Plan dates", ButtonKind::Primary)
                            .on_click(cx.listener(Self::plan_dates)),
                    )
                    .child(
                        action_button("apply-dates", "Apply dates...", ButtonKind::Secondary)
                            .on_click(cx.listener(|this, event, window, cx| {
                                this.ask_confirm(ConfirmAction::ApplyDates, event, window, cx)
                            })),
                    )
                    .child(helper_text(format!(
                        "Group by {}.",
                        self.model.granularity.label()
                    ))),
            );
        if let Some(dates) = &self.model.dates {
            content = content.child(
                section_card()
                    .flex()
                    .items_center()
                    .gap(px(32.))
                    .flex_wrap()
                    .child(metric("Files", dates.total_files.to_string()))
                    .child(metric("Dated", dates.dated.to_string()))
                    .child(metric("Undated", dates.undated.to_string()))
                    .child(metric("Groups", dates.groups.to_string()))
                    .child(metric("Moved", dates.placed.to_string()))
                    .child(metric(
                        "Status",
                        if dates.applied {
                            "Applied".into()
                        } else {
                            "Dry-run".into()
                        },
                    )),
            );
            content = content.child(helper_text(format!(
                "Copied {} · linked {} · skipped {} · dedup skipped {} · errors {}",
                dates.copied, dates.hardlinked, dates.skipped, dates.skipped_dedup, dates.errors
            )));
        }
        content
    }

    fn render_dedup_tab(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut content = div()
            .id("plan-dedup-scroll")
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_y_scroll()
            .px(px(24.))
            .py(px(20.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(helper_text(
                "Find duplicate copies. Apply moves copies to staging and keeps one keeper.",
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        action_button("plan-dedup", "Plan duplicates", ButtonKind::Primary)
                            .on_click(cx.listener(Self::plan_dedup)),
                    )
                    .child(
                        action_button("apply-dedup", "Apply duplicates...", ButtonKind::Secondary)
                            .on_click(cx.listener(|this, event, window, cx| {
                                this.ask_confirm(ConfirmAction::ApplyDedup, event, window, cx)
                            })),
                    ),
            );
        if let Some(dedup) = &self.model.dedup {
            content = content.child(
                section_card()
                    .flex()
                    .items_center()
                    .gap(px(32.))
                    .flex_wrap()
                    .child(metric("Groups", dedup.groups.to_string()))
                    .child(metric("Copies", dedup.copies.to_string()))
                    .child(metric("Review only", dedup.review_groups.to_string()))
                    .child(metric("Reclaimable", human_bytes(dedup.bytes_reclaimable)))
                    .child(metric("Errors", dedup.errors.to_string())),
            );
        }
        if let Some(apply) = &self.model.apply {
            content = content.child(
                section_card()
                    .flex()
                    .items_center()
                    .gap(px(32.))
                    .flex_wrap()
                    .child(metric("Placed", apply.placed.to_string()))
                    .child(metric("Linked", apply.hardlinked.to_string()))
                    .child(metric("Copied", apply.copied.to_string()))
                    .child(metric("Skipped", apply.skipped.to_string()))
                    .child(metric("Conflicts", apply.conflicts.to_string()))
                    .child(metric("Errors", apply.errors.to_string())),
            );
            content = content.child(helper_text(format!("Staged: {}", human_bytes(apply.bytes))));
        }
        content
    }

    fn render_review_tab(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut content = div()
            .id("plan-review-scroll")
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_y_scroll()
            .px(px(24.))
            .py(px(20.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(helper_text(
                "Build a local page to approve or reject review-only matches. Run Plan duplicates first.",
            ))
            .child(
                action_button("generate-review", "Generate review page", ButtonKind::Primary)
                    .on_click(cx.listener(Self::generate_review)),
            );
        if let Some(review) = &self.model.review {
            content = content.child(
                section_card()
                    .flex()
                    .items_center()
                    .gap(px(32.))
                    .flex_wrap()
                    .child(metric("Groups", review.groups.to_string()))
                    .child(metric("Copies", review.copies.to_string()))
                    .child(metric("Previews", review.thumbs_ok.to_string()))
                    .child(metric("Unavailable", review.thumbs_missing.to_string())),
            );
            content = content
                .child(helper_text(format!("Page: {}", review.html)))
                .child(helper_text(format!(
                    "Approved decisions file: {}",
                    review.decisions_path
                )));
        }
        content
    }

    fn render_history(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut content = div()
            .id("history-scroll")
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_y_scroll()
            .px(px(24.))
            .py(px(20.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .child(helper_text(
                        "All file actions. Undo restores moved files after a content check.",
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                action_button("undo-request", "Undo...", ButtonKind::DangerOutline)
                                    .on_click(cx.listener(|this, event, window, cx| {
                                        this.ask_confirm(ConfirmAction::Undo, event, window, cx)
                                    })),
                            )
                            .child(
                                action_button("refresh-history", "Refresh", ButtonKind::Ghost)
                                    .on_click(cx.listener(Self::refresh_worker)),
                            ),
                    ),
            );
        if let Some(undo) = &self.model.undo {
            content = content.child(helper_text(format!(
                "Last undo: restored {}, removed {}, skipped {}, {} errors in {} ms",
                undo.restored, undo.removed, undo.skipped, undo.errors, undo.elapsed_ms
            )));
        }
        let table_header = div()
            .flex()
            .gap(px(16.))
            .px(px(12.))
            .pb(px(8.))
            .border_b_1()
            .border_color(rgb(OUTLINE_VARIANT))
            .text_size(px(11.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(ON_SURFACE_VARIANT))
            .child(div().w(px(140.)).child("Time"))
            .child(div().w(px(220.)).child("Action"))
            .child(div().w(px(88.)).child("Status"))
            .child(div().flex_1().child("Path"));
        let mut rows = vec![table_header.into_any_element()];
        if self.model.history.is_empty() {
            rows.push(
                div()
                    .pt(px(16.))
                    .child(helper_text("No actions yet."))
                    .into_any_element(),
            );
        } else {
            for entry in self.model.history.iter().take(200) {
                let (status, color) = status_label(&entry.status);
                let path = if entry.dst.is_empty() {
                    &entry.src
                } else {
                    &entry.dst
                };
                let time = entry.ts.get(0..16).unwrap_or(&entry.ts);
                rows.push(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .px(px(12.))
                        .py(px(10.))
                        .border_b_1()
                        .border_color(rgb(OUTLINE_VARIANT))
                        .text_size(px(12.))
                        .child(
                            div()
                                .w(px(140.))
                                .text_color(rgb(ON_SURFACE_VARIANT))
                                .child(time.to_string()),
                        )
                        .child(
                            div()
                                .w(px(220.))
                                .text_color(rgb(ON_SURFACE))
                                .truncate()
                                .child(action_label(&entry.op)),
                        )
                        .child(
                            div()
                                .w(px(88.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(color))
                                .child(status),
                        )
                        .child(
                            div()
                                .flex_1()
                                .truncate()
                                .text_color(rgb(ON_SURFACE_VARIANT))
                                .child(path.clone()),
                        )
                        .into_any_element(),
                );
            }
            if self.model.history.len() > 200 {
                rows.push(
                    div()
                        .pt(px(10.))
                        .text_size(px(12.))
                        .text_color(rgb(ON_SURFACE_VARIANT))
                        .child(format!(
                            "Showing the latest 200 of {} actions.",
                            self.model.history.len()
                        ))
                        .into_any_element(),
                );
            }
        }
        content = content.child(div().flex().flex_col().children(rows));
        content.into_any_element()
    }

    fn render_settings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let folder_row = |label: &'static str, value: &Path| {
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .py(px(10.))
                .border_b_1()
                .border_color(rgb(OUTLINE_VARIANT))
                .child(
                    div()
                        .w(px(120.))
                        .text_size(px(13.))
                        .text_color(rgb(ON_SURFACE_VARIANT))
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_size(px(13.))
                        .text_color(rgb(ON_SURFACE))
                        .child(value.display().to_string()),
                )
        };
        div()
            .id("settings-scroll")
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_y_scroll()
            .px(px(24.))
            .py(px(20.))
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(section_heading("Date sorting"))
                    .child(helper_text("Set the folder group used by the date sort."))
                    .child(
                        div().flex().items_center().gap(px(4.)).children(
                            GranularityChoice::ALL.into_iter().enumerate().map(
                                |(index, choice)| {
                                    let active = self.model.granularity == choice;
                                    action_button(
                                        [
                                            "granularity-year",
                                            "granularity-month",
                                            "granularity-week",
                                        ][index],
                                        choice.label(),
                                        if active {
                                            ButtonKind::Primary
                                        } else {
                                            ButtonKind::Secondary
                                        },
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| this.set_granularity(choice, cx),
                                    ))
                                },
                            ),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(section_heading("Folders"))
                    .child(folder_row("Library folder", &self.model.root))
                    .child(folder_row("Output folder", &self.model.out_dir))
                    .child(folder_row("Data folder", &self.model.data_dir))
                    .child(folder_row("Cache folder", &self.model.cache_dir))
                    .child(
                        div()
                            .pt(px(10.))
                            .flex()
                            .gap(px(8.))
                            .child(
                                action_button(
                                    "settings-choose",
                                    "Choose library folder",
                                    ButtonKind::Secondary,
                                )
                                .on_click(cx.listener(Self::open_picker)),
                            )
                            .child(
                                action_button(
                                    "settings-rescan",
                                    "Rescan library",
                                    ButtonKind::Ghost,
                                )
                                .on_click(cx.listener(Self::reload_library)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(section_heading("How sift works"))
                    .child(helper_text("Plans run first and do not move files."))
                    .child(helper_text("Apply actions ask for confirmation."))
                    .child(helper_text(
                        "Undo checks file content before it restores a file.",
                    ))
                    .child(helper_text("Review decisions stay in the data folder.")),
            )
            .into_any_element()
    }

    fn render_confirm_modal(&self, action: ConfirmAction, cx: &mut Context<Self>) -> AnyElement {
        let confirm_kind = if action == ConfirmAction::Undo {
            ButtonKind::Danger
        } else {
            ButtonKind::Primary
        };
        modal_overlay(
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(ON_SURFACE))
                        .child(action.title()),
                )
                .child(helper_text(action.detail()))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            action_button("confirm-cancel", "Cancel", ButtonKind::Secondary)
                                .on_click(cx.listener(Self::cancel_confirm)),
                        )
                        .child(
                            action_button("confirm-ok", "Confirm", confirm_kind)
                                .on_click(cx.listener(Self::confirm_action)),
                        ),
                ),
        )
        .into_any_element()
    }

    fn render_progress_modal(&self, update: &ProgressUpdate, cx: &mut Context<Self>) -> AnyElement {
        let fraction = if update.total > 0 {
            (update.done as f32 / update.total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        modal_overlay(
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(ON_SURFACE))
                        .child(update.op.label()),
                )
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_size(px(12.))
                        .text_color(rgb(ON_SURFACE_VARIANT))
                        .child(format!("Phase: {}", update.phase))
                        .child(format!(
                            "{} of {} {}",
                            update.done,
                            if update.total == 0 {
                                "?".into()
                            } else {
                                update.total.to_string()
                            },
                            update.unit
                        )),
                )
                .child(
                    div()
                        .h(px(6.))
                        .w_full()
                        .rounded(px(3.))
                        .bg(rgb(SURFACE_CONTAINER_HIGH))
                        .child(
                            div()
                                .h_full()
                                .w(relative(fraction))
                                .rounded(px(3.))
                                .bg(rgb(PRIMARY)),
                        ),
                )
                .child(helper_text(update.message.clone()))
                .child(
                    div().flex().justify_end().child(
                        action_button("cancel-progress", "Cancel", ButtonKind::Secondary)
                            .on_click(cx.listener(Self::cancel_active)),
                    ),
                ),
        )
        .into_any_element()
    }

    fn render_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.model.ready && self.model.busy.is_none() {
            return div()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .flex()
                .flex_col()
                .child(self.render_gate(cx))
                .into_any_element();
        }
        let body: AnyElement = match self.model.screen {
            Screen::Library => self.render_library(window, cx),
            Screen::Overview => self.render_overview(cx),
            Screen::Plan => self.render_plan(cx),
            Screen::History => self.render_history(cx),
            Screen::Settings => self.render_settings(cx),
        };
        div()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .flex()
            .flex_col()
            .child(self.render_banners(cx))
            .child(body)
            .into_any_element()
    }
}

fn render_tile(
    item: MediaItem,
    index: usize,
    cache: Entity<LruImageCache>,
    selected: bool,
    view: Entity<GalleryApp>,
) -> impl IntoElement {
    let extension = SharedString::from(item.ext.to_ascii_uppercase());
    let name = SharedString::from(item.name);
    div()
        .id(("tile", index))
        .flex_1()
        .h(px(TILE_HEIGHT))
        .flex()
        .flex_col()
        .bg(rgb(SURFACE_CONTAINER_LOWEST))
        .rounded(px(RADIUS))
        .border_1()
        .border_color(if selected {
            rgb(PRIMARY)
        } else {
            rgb(OUTLINE_VARIANT)
        })
        .when(selected, |tile| tile.border_2())
        .shadow_sm()
        .overflow_hidden()
        .cursor_pointer()
        .hover(|style| style.shadow_md())
        .on_click(move |_, _, cx| {
            view.update(cx, |this, cx| this.select(index, cx));
        })
        .child(
            div()
                .flex_1()
                .w_full()
                .overflow_hidden()
                .bg(rgb(SURFACE_CONTAINER_HIGH))
                .child(
                    img(item.path)
                        .image_cache(&cache)
                        .size_full()
                        .object_fit(ObjectFit::Cover),
                ),
        )
        .child(
            div()
                .h(px(32.))
                .px(px(10.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(rgb(ON_SURFACE))
                        .child(name),
                )
                .child(
                    div()
                        .text_size(px(10.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(ON_SURFACE_VARIANT))
                        .child(extension),
                ),
        )
}

impl Render for GalleryApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = div()
            .relative()
            .size_full()
            .flex()
            .font_family(ui_font())
            .bg(rgb(SURFACE))
            .text_color(rgb(ON_SURFACE))
            .child(self.render_sidebar(cx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(self.render_header())
                    .child(self.render_body(window, cx)),
            );
        if let Some(action) = self.model.confirm
            && self.model.busy.is_none()
        {
            root = root.child(self.render_confirm_modal(action, cx));
        }
        if let Some(progress) = self.model.busy.clone() {
            root = root.child(self.render_progress_modal(&progress, cx));
        }
        root
    }
}

fn default_dirs() -> (PathBuf, PathBuf, PathBuf) {
    let data_dir = std::env::var_os("SIFT_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| ProjectDirs::from("", "", "sift").map(|p| p.data_dir().to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("sift-data"));
    let cache_dir = std::env::var_os("SIFT_CACHE_DIR")
        .map(PathBuf::from)
        .or_else(|| ProjectDirs::from("", "", "sift").map(|p| p.cache_dir().to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("sift-cache"));
    let out_dir = std::env::var_os("SIFT_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if let Some(dirs) = UserDirs::new() {
                if let Some(pictures) = dirs.picture_dir() {
                    return pictures.join("sift-sorted");
                }
                return dirs.home_dir().join("Pictures").join("sift-sorted");
            }
            PathBuf::from("sift-sorted")
        });
    (data_dir, cache_dir, out_dir)
}

pub fn run(root: PathBuf, limit: usize) -> Result<(), String> {
    let library = scan_media(&root, limit).map_err(|err| err.to_string())?;
    let (data_dir, cache_dir, out_dir) = default_dirs();
    let config = CoreConfig::new(data_dir, cache_dir, out_dir);
    eprintln!(
        "sift-gpui: loaded {} of {} images from {}",
        library.items.len(),
        library.total_found,
        library.root.display()
    );
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            install_theme(cx);
            let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("sift".into()),
                    ..Default::default()
                }),
                app_id: Some("sift-gpui".into()),
                window_min_size: Some(size(px(720.), px(540.))),
                ..Default::default()
            };
            let library = library.clone();
            let config = config.clone();
            gpui_kit::open_window(options, cx, move |window, cx| {
                let library = library.clone();
                let config = config.clone();
                cx.new(move |cx| GalleryApp::new(config.clone(), library.clone(), window, cx))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    fn tmpdir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "sift-gpui-mvp-{tag}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn recv_until<T>(
        rx: &mpsc::Receiver<WorkerMsg>,
        mut pick: impl FnMut(&WorkerMsg) -> Option<T>,
    ) -> T {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let msg = rx
                .recv_timeout(remaining)
                .expect("worker message before timeout");
            if let Some(value) = pick(&msg) {
                return value;
            }
        }
    }

    fn finish_op(rx: &mpsc::Receiver<WorkerMsg>, want: OpKind) -> Result<UiPayload, UiError> {
        recv_until(rx, |msg| match msg {
            WorkerMsg::Finished { op, result } if *op == want => Some(result.clone()),
            _ => None,
        })
    }

    #[test]
    fn worker_scan_plan_apply_undo_and_cancel() {
        let dir = tmpdir("flow");
        let root = dir.join("root");
        std::fs::create_dir_all(&root).unwrap();
        let src = root.join("IMG_20240101_011233.jpg");
        std::fs::write(&src, b"worker-flow-data").unwrap();
        let config = CoreConfig::new(dir.join("data"), dir.join("cache"), dir.join("out"));
        let (msg_tx, msg_rx) = mpsc::channel();
        let cmd_tx = spawn_worker(config, msg_tx);
        cmd_tx.send(WorkerCmd::Open).unwrap();
        recv_until(&msg_rx, |msg| match msg {
            WorkerMsg::Opened { .. } => Some(()),
            WorkerMsg::OpenFailed(err) => panic!("open failed: {err:?}"),
            _ => None,
        });

        // pre-cancelled scan returns typed cancelled without touching files
        let cancel = CancelToken::new();
        cancel.cancel();
        cmd_tx
            .send(WorkerCmd::Scan {
                root: root.clone(),
                cancel,
            })
            .unwrap();
        let err = finish_op(&msg_rx, OpKind::Scan).unwrap_err();
        assert_eq!(err.code, "cancelled");

        cmd_tx
            .send(WorkerCmd::Scan {
                root: root.clone(),
                cancel: CancelToken::new(),
            })
            .unwrap();
        let scan = finish_op(&msg_rx, OpKind::Scan).unwrap();
        match scan {
            UiPayload::Scanned(summary) => assert_eq!(summary.files_found, 1),
            other => panic!("unexpected scan payload: {other:?}"),
        }

        cmd_tx
            .send(WorkerCmd::Dates {
                granularity: GranularityChoice::Month,
                apply: false,
                cancel: CancelToken::new(),
            })
            .unwrap();
        match finish_op(&msg_rx, OpKind::PlanDates).unwrap() {
            UiPayload::Dates(summary) => {
                assert!(!summary.applied);
                assert_eq!(summary.total_files, 1);
                assert_eq!(summary.dated, 1);
            }
            other => panic!("unexpected plan payload: {other:?}"),
        }
        assert!(src.exists(), "dry-run must not move files");

        cmd_tx
            .send(WorkerCmd::Dates {
                granularity: GranularityChoice::Month,
                apply: true,
                cancel: CancelToken::new(),
            })
            .unwrap();
        match finish_op(&msg_rx, OpKind::ApplyDates).unwrap() {
            UiPayload::Dates(summary) => {
                assert!(summary.applied);
                assert_eq!(summary.placed, 1);
                assert_eq!(summary.errors, 0);
            }
            other => panic!("unexpected apply payload: {other:?}"),
        }
        assert!(!src.exists(), "apply should move source into dated output");

        cmd_tx
            .send(WorkerCmd::Undo {
                cancel: CancelToken::new(),
            })
            .unwrap();
        match finish_op(&msg_rx, OpKind::Undo).unwrap() {
            UiPayload::Undone(summary) => {
                assert_eq!(summary.restored, 1);
                assert_eq!(summary.errors, 0);
            }
            other => panic!("unexpected undo payload: {other:?}"),
        }
        assert!(src.exists(), "undo should restore source");
        let history = recv_until(&msg_rx, |msg| match msg {
            WorkerMsg::Sync { history, .. } if !history.is_empty() => Some(history.clone()),
            _ => None,
        });
        assert!(history.iter().any(|entry| entry.op == "undo:move"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
