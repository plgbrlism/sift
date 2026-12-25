#![cfg(target_os = "linux")]

use anyhow::Result;
use directories::{ProjectDirs, UserDirs};
use gpui_kit::component::Theme;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Context, Entity, FontWeight, ImageCache, ImageCacheError,
    ImageCacheItem, IntoElement, ObjectFit, ParentElement, PathPromptOptions, Render, RenderImage,
    Resource, SharedString, Styled, TitlebarOptions, Window, WindowBounds, WindowOptions, div,
    hash, img, px, relative, rgb, size, uniform_list,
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
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use sift_gpui::design::{
    APP_BAR_HEIGHT, BACKGROUND, DIVIDER, ERROR, GRID_GAP, GRID_PADDING, MUTED_TEXT, ON_BACKGROUND,
    ON_PRIMARY, ON_PRIMARY_LIGHT, ON_SURFACE, PRIMARY, PRIMARY_VARIANT, RADIUS, ROW_HEIGHT,
    SURFACE, SURFACE_VARIANT, TAB_HEIGHT, THUMB_PLACEHOLDER, TILE_HEIGHT,
};
use sift_gpui::library::{
    DEFAULT_LIMIT, Library, MediaFilter, MediaItem, filtered_indices, grid_columns, grid_rows,
    scan_media,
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

pub fn install_md2_theme(cx: &mut App) {
    Theme::update(cx, |theme| {
        theme.font_family = "Roboto".into();
        theme.font_size = px(14.);
        theme.radius = px(RADIUS);
        theme.radius_lg = px(RADIUS);
        theme.focus_ring = false;
        theme.colors.primary = rgb(PRIMARY).into();
        theme.colors.primary_active = rgb(PRIMARY_VARIANT).into();
        theme.colors.primary_hover = rgb(PRIMARY_VARIANT).into();
        theme.colors.primary_foreground = rgb(ON_PRIMARY).into();
        theme.colors.secondary = rgb(0x03DAC6).into();
        theme.colors.secondary_active = rgb(0x018786).into();
        theme.colors.secondary_hover = rgb(0x018786).into();
        theme.colors.secondary_foreground = rgb(0x000000).into();
        theme.colors.background = rgb(BACKGROUND).into();
        theme.colors.foreground = rgb(ON_BACKGROUND).into();
        theme.colors.border = rgb(DIVIDER).into();
        theme.colors.muted = rgb(SURFACE_VARIANT).into();
        theme.colors.muted_foreground = rgb(MUTED_TEXT).into();
        theme.colors.accent = rgb(PRIMARY).into();
        theme.colors.accent_foreground = rgb(ON_PRIMARY).into();
        theme.colors.danger = rgb(ERROR).into();
        theme.colors.danger_active = rgb(ERROR).into();
        theme.colors.danger_hover = rgb(ERROR).into();
        theme.colors.danger_foreground = rgb(0xFFFFFF).into();
        theme.colors.ring = rgb(PRIMARY).into();
        theme.colors.caret = rgb(PRIMARY).into();
        theme.colors.popover = rgb(SURFACE).into();
        theme.colors.popover_foreground = rgb(ON_SURFACE).into();
        theme.colors.list = rgb(SURFACE).into();
        theme.colors.list_hover = rgb(SURFACE_VARIANT).into();
        theme.colors.list_active = rgb(SURFACE_VARIANT).into();
        theme.colors.input = rgb(DIVIDER).into();
    });
}

fn card() -> gpui_kit::Div {
    div()
        .bg(rgb(SURFACE))
        .rounded(px(RADIUS))
        .shadow_md()
        .p(px(18.))
}

fn button(
    id: &'static str,
    label: &'static str,
    primary: bool,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .px(px(14.))
        .py(px(9.))
        .rounded(px(RADIUS))
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .when(primary, |button| {
            button
                .bg(rgb(PRIMARY))
                .text_color(rgb(ON_PRIMARY))
                .hover(|style| style.bg(rgb(PRIMARY_VARIANT)).shadow_md())
        })
        .when(!primary, |button| {
            button
                .bg(rgb(SURFACE))
                .text_color(rgb(PRIMARY))
                .border_1()
                .border_color(rgb(PRIMARY))
                .hover(|style| style.bg(rgb(0xEDE7F6)))
        })
        .child(label)
}

fn metric(label: &'static str, value: String) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .min_w(px(96.))
        .child(
            div()
                .text_size(px(11.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(MUTED_TEXT))
                .child(label),
        )
        .child(
            div()
                .text_size(px(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(ON_SURFACE))
                .child(value),
        )
}

fn confirm_panel(
    action: ConfirmAction,
    on_confirm: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .p(px(16.))
        .rounded(px(RADIUS))
        .bg(rgb(0xFFF8E1))
        .border_1()
        .border_color(rgb(0xFFE082))
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .text_size(px(15.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(ON_SURFACE))
                .child(action.title()),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(rgb(MUTED_TEXT))
                .child(action.detail()),
        )
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(button("confirm-action", "CONFIRM", true).on_click(on_confirm))
                .child(button("cancel-confirm", "CANCEL", false).on_click(on_cancel)),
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
}

impl GalleryApp {
    pub fn new(config: CoreConfig, library: Library, cx: &mut Context<Self>) -> Self {
        let model = AppModel::new(
            library.root.clone(),
            config.out_dir.clone(),
            config.data_dir.clone(),
            config.cache_dir.clone(),
        );
        let (msg_tx, msg_rx) = mpsc::channel::<WorkerMsg>();
        let cmd_tx = spawn_worker(config, msg_tx);
        let _ = cmd_tx.send(WorkerCmd::Open);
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
                .finish_op(op, Err(UiError::new("worker", "worker channel closed")));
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

    fn set_filter(&mut self, filter: MediaFilter, cx: &mut Context<Self>) {
        if self.filter == filter {
            return;
        }
        self.filter = filter;
        self.filtered = Rc::new(filtered_indices(&self.items, filter));
        cx.notify();
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.selected != Some(index) {
            self.selected = Some(index);
            cx.notify();
        }
    }

    fn apply_library(&mut self, library: Library) {
        self.total_found = library.total_found;
        self.items = Rc::new(library.items);
        self.filtered = Rc::new(filtered_indices(&self.items, self.filter));
        self.selected = None;
    }

    fn reload_library(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        match scan_media(&self.model.root, DEFAULT_LIMIT) {
            Ok(library) => self.apply_library(library),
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
                    app.apply_library(library);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn render_app_bar(&self) -> impl IntoElement {
        div()
            .h(px(APP_BAR_HEIGHT))
            .w_full()
            .px(px(GRID_PADDING))
            .flex()
            .items_center()
            .justify_between()
            .bg(rgb(PRIMARY))
            .shadow_md()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .size(px(36.))
                            .rounded(px(18.))
                            .bg(rgb(PRIMARY_VARIANT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(18.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ON_PRIMARY))
                            .child("s"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(20.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(ON_PRIMARY))
                                    .child("sift desktop"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(ON_PRIMARY_LIGHT))
                                    .child("Material Design 2 · Linux Wayland · local only"),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .px(px(10.))
                            .py(px(4.))
                            .rounded(px(12.))
                            .bg(rgb(PRIMARY_VARIANT))
                            .text_size(px(10.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(ON_PRIMARY))
                            .child(if self.model.ready {
                                "ENGINE READY"
                            } else {
                                "ENGINE OFFLINE"
                            }),
                    )
                    .child(
                        div()
                            .px(px(10.))
                            .py(px(4.))
                            .rounded(px(12.))
                            .bg(rgb(ON_PRIMARY))
                            .text_size(px(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(PRIMARY))
                            .child("MD2"),
                    ),
            )
    }

    fn render_nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .h(px(TAB_HEIGHT))
            .w_full()
            .px(px(GRID_PADDING))
            .flex()
            .items_end()
            .gap(px(4.))
            .bg(rgb(SURFACE))
            .border_b_1()
            .border_color(rgb(DIVIDER))
            .children(Screen::ALL.into_iter().enumerate().map(|(index, screen)| {
                let active = self.model.screen == screen;
                div()
                    .id(("screen-tab", index))
                    .h_full()
                    .px(px(16.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .border_b_2()
                    .when(active, |tab| tab.border_color(rgb(PRIMARY)))
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if active {
                        rgb(PRIMARY)
                    } else {
                        rgb(MUTED_TEXT)
                    })
                    .hover(|style| style.bg(rgb(SURFACE_VARIANT)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.model.navigate(screen);
                        cx.notify();
                    }))
                    .child(screen.label())
            }))
    }

    fn render_engine_gate(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (code, message) = match &self.model.error {
            Some(err) => (err.code.clone(), err.message.clone()),
            None => (
                "starting".into(),
                "Opening catalog and data-dir lock...".into(),
            ),
        };
        div()
            .flex_1()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                card()
                    .max_w(px(560.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(18.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(ON_SURFACE))
                            .child("Catalog unavailable"),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(ERROR))
                            .child(code),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(rgb(MUTED_TEXT))
                            .child(message),
                    )
                    .child(
                        button("retry-open", "RETRY", true)
                            .on_click(cx.listener(Self::open_engine)),
                    ),
            )
    }

    fn render_progress(&self, update: &ProgressUpdate, cx: &mut Context<Self>) -> impl IntoElement {
        let fraction = if update.total > 0 {
            (update.done as f32 / update.total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        div()
            .flex_1()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                card()
                    .max_w(px(560.))
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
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
                            .text_color(rgb(MUTED_TEXT))
                            .child(format!("phase: {}", update.phase))
                            .child(format!(
                                "{} / {} {}",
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
                            .h(px(4.))
                            .w_full()
                            .rounded(px(2.))
                            .bg(rgb(DIVIDER))
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(fraction))
                                    .rounded(px(2.))
                                    .bg(rgb(PRIMARY)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED_TEXT))
                            .child(update.message.clone()),
                    )
                    .child(
                        div().flex().justify_end().child(
                            button("cancel-op", "CANCEL", false)
                                .on_click(cx.listener(Self::cancel_active)),
                        ),
                    ),
            )
    }

    fn render_banner(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .px(px(GRID_PADDING))
            .pt(px(12.))
            .when_some(self.model.error.clone(), |col, err| {
                col.child(
                    div()
                        .px(px(14.))
                        .py(px(10.))
                        .rounded(px(RADIUS))
                        .bg(rgb(0xFFEBEE))
                        .border_1()
                        .border_color(rgb(0xFFCDD2))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.))
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(13.))
                                .text_color(rgb(ERROR))
                                .child(format!("[{}] {}", err.code, err.message)),
                        )
                        .child(
                            button("dismiss-error", "DISMISS", false)
                                .on_click(cx.listener(Self::dismiss_error)),
                        ),
                )
            })
            .when_some(self.model.last_result.clone(), |col, result| {
                col.child(
                    div()
                        .px(px(14.))
                        .py(px(9.))
                        .rounded(px(RADIUS))
                        .bg(rgb(0xE8F5E9))
                        .border_1()
                        .border_color(rgb(0xC8E6C9))
                        .text_size(px(12.))
                        .text_color(rgb(0x1B5E20))
                        .child(result),
                )
            })
            .when_some(self.model.recovery_note.clone(), |col, note| {
                col.child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(MUTED_TEXT))
                        .child(note),
                )
            })
    }

    fn render_overview(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let overview = self.model.overview.clone();
        let mut content = div()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .id("scroll-0")
            .overflow_y_scroll()
            .p(px(GRID_PADDING))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(18.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(ON_SURFACE))
                            .child("Library overview"),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(button("scan-root", "SCAN ROOT", true).on_click(cx.listener(Self::scan)))
                            .child(button("refresh-overview", "REFRESH", false).on_click(cx.listener(Self::refresh_worker))),
                    ),
            )
            .child(
                card().flex().flex_col().gap(px(12.)).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(24.))
                        .flex_wrap()
                        .child(metric(
                            "FILES",
                            overview.as_ref().map(|o| o.files.to_string()).unwrap_or_else(|| "0".into()),
                        ))
                        .child(metric(
                            "IMAGES",
                            overview.as_ref().map(|o| o.images.to_string()).unwrap_or_else(|| "0".into()),
                        ))
                        .child(metric(
                            "VIDEOS",
                            overview.as_ref().map(|o| o.videos.to_string()).unwrap_or_else(|| "0".into()),
                        ))
                        .child(metric(
                            "UNIQUE HASHES",
                            overview.as_ref().map(|o| o.unique_hashes.to_string()).unwrap_or_else(|| "0".into()),
                        ))
                        .child(metric(
                            "HISTORY",
                            overview.as_ref().map(|o| o.history_entries.to_string()).unwrap_or_else(|| "0".into()),
                        )),
                )
                .when_some(overview.clone(), |card, overview| {
                    card.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(24.))
                            .flex_wrap()
                            .child(metric(
                                "DEDUP GROUPS",
                                format!(
                                    "{} ({} review)",
                                    overview.dedup_groups, overview.dedup_review_groups
                                ),
                            ))
                            .child(metric(
                                "RECLAIMABLE",
                                format!(
                                    "{} copies · {} bytes",
                                    overview.dedup_copies, overview.dedup_bytes_reclaimable
                                ),
                            ))
                            .child(metric(
                                "DATES",
                                format!(
                                    "{} files · {} dated · {} undated",
                                    overview.dates_files,
                                    overview.dates_dated,
                                    overview.dates_undated
                                ),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(MUTED_TEXT))
                                    .child("ROOTS"),
                            )
                            .children(if overview.roots.is_empty() {
                                vec![div()
                                    .text_size(px(12.))
                                    .text_color(rgb(MUTED_TEXT))
                                    .child("No roots scanned yet")
                                    .into_any_element()]
                            } else {
                                overview
                                    .roots
                                    .iter()
                                    .map(|(id, path)| {
                                        div()
                                            .text_size(px(12.))
                                            .text_color(rgb(ON_SURFACE))
                                            .child(format!("{id} · {path}"))
                                            .into_any_element()
                                    })
                                    .collect()
                            }),
                    )
                }),
            )
            .when_some(self.model.scan.clone(), |content, scan| {
                content.child(
                    card().child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED_TEXT))
                            .child(format!(
                                "Last scan: {} media ({} images, {} videos), {} hashed, {} reused, {} hardlinked, {} unsupported, {} errors",
                                scan.files_found,
                                scan.images,
                                scan.videos,
                                scan.hashed,
                                scan.reused,
                                scan.hardlinked,
                                scan.skipped_unsupported,
                                scan.errors
                            )),
                    ),
                )
            });
        content = content.child(
            card()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(PRIMARY))
                        .child("SAFE WORKFLOW"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(MUTED_TEXT))
                        .child(format!(
                            "Root: {}\nOutput: {}\nData: {}\nCache: {}",
                            self.model.root.display(),
                            self.model.out_dir.display(),
                            self.model.data_dir.display(),
                            self.model.cache_dir.display(),
                        )),
                ),
        );
        content
    }

    fn render_plan(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = div()
            .flex()
            .items_center()
            .gap(px(4.))
            .border_b_1()
            .border_color(rgb(DIVIDER))
            .children(PlanTab::ALL.into_iter().enumerate().map(|(index, tab)| {
                let active = self.model.plan_tab == tab;
                div()
                    .id(("plan-tab", index))
                    .px(px(14.))
                    .py(px(10.))
                    .cursor_pointer()
                    .border_b_2()
                    .when(active, |element| element.border_color(rgb(PRIMARY)))
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if active {
                        rgb(PRIMARY)
                    } else {
                        rgb(MUTED_TEXT)
                    })
                    .hover(|style| style.bg(rgb(SURFACE_VARIANT)))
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
            .id("scroll-1")
            .overflow_y_scroll()
            .p(px(GRID_PADDING))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(tabs)
            .child(body)
    }

    fn render_dates_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        button("plan-dates", "PLAN DATES", true)
                            .on_click(cx.listener(Self::plan_dates)),
                    )
                    .child(
                        button("apply-dates", "APPLY DATES...", false)
                            .on_click(cx.listener(|this, ev, window, cx| {
                                this.ask_confirm(ConfirmAction::ApplyDates, ev, window, cx)
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED_TEXT))
                            .child(format!(
                                "granularity: {} · dry-run by default",
                                self.model.granularity.label()
                            )),
                    ),
            )
            .when(self.model.confirm == Some(ConfirmAction::ApplyDates), |col| {
                col.child(confirm_panel(
                    ConfirmAction::ApplyDates,
                    cx.listener(Self::confirm_action),
                    cx.listener(Self::cancel_confirm),
                ))
            })
            .when_some(self.model.dates.clone(), |col, dates| {
                col.child(
                    card().flex().flex_col().gap(px(8.)).child(
                        div()
                            .flex()
                            .gap(px(24.))
                            .flex_wrap()
                            .child(metric("STATUS", if dates.applied { "APPLIED" } else { "DRY-RUN" }.into()))
                            .child(metric("FILES", dates.total_files.to_string()))
                            .child(metric("DATED", dates.dated.to_string()))
                            .child(metric("UNDATED", dates.undated.to_string()))
                            .child(metric("GROUPS", dates.groups.to_string()))
                            .child(metric("MOVED", dates.placed.to_string())),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED_TEXT))
                            .child(format!(
                                "copied cross-volume {} · linked {} · skipped {} · dedup skipped {} · errors {}",
                                dates.copied,
                                dates.hardlinked,
                                dates.skipped,
                                dates.skipped_dedup,
                                dates.errors
                            )),
                    ),
                )
            })
    }

    fn render_dedup_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        button("plan-dedup", "PLAN DEDUP", true)
                            .on_click(cx.listener(Self::plan_dedup)),
                    )
                    .child(
                        button("apply-dedup", "APPLY DEDUP...", false).on_click(cx.listener(
                            |this, ev, window, cx| {
                                this.ask_confirm(ConfirmAction::ApplyDedup, ev, window, cx)
                            },
                        )),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED_TEXT))
                            .child("moves duplicate copies to reversible staging; keepers stay"),
                    ),
            )
            .when(
                self.model.confirm == Some(ConfirmAction::ApplyDedup),
                |col| {
                    col.child(confirm_panel(
                        ConfirmAction::ApplyDedup,
                        cx.listener(Self::confirm_action),
                        cx.listener(Self::cancel_confirm),
                    ))
                },
            )
            .when_some(self.model.dedup.clone(), |col, dedup| {
                col.child(
                    card().flex().flex_col().gap(px(8.)).child(
                        div()
                            .flex()
                            .gap(px(24.))
                            .flex_wrap()
                            .child(metric("GROUPS", dedup.groups.to_string()))
                            .child(metric("COPIES", dedup.copies.to_string()))
                            .child(metric("REVIEW ONLY", dedup.review_groups.to_string()))
                            .child(metric(
                                "RECLAIMABLE",
                                format!("{} bytes", dedup.bytes_reclaimable),
                            ))
                            .child(metric("ERRORS", dedup.errors.to_string())),
                    ),
                )
            })
            .when_some(self.model.apply.clone(), |col, apply| {
                col.child(
                    card()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex()
                                .gap(px(24.))
                                .flex_wrap()
                                .child(metric("PLACED", apply.placed.to_string()))
                                .child(metric("LINKED", apply.hardlinked.to_string()))
                                .child(metric("COPIED", apply.copied.to_string()))
                                .child(metric("SKIPPED", apply.skipped.to_string()))
                                .child(metric("CONFLICTS", apply.conflicts.to_string()))
                                .child(metric("ERRORS", apply.errors.to_string())),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(MUTED_TEXT))
                                .child(format!("{} bytes staged", apply.bytes)),
                        ),
                )
            })
    }

    fn render_review_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        button("generate-review", "GENERATE REVIEW", true)
                            .on_click(cx.listener(Self::generate_review)),
                    )
                    .child(div().text_size(px(12.)).text_color(rgb(MUTED_TEXT)).child(
                        "builds static preview page for review-only groups; plan dedup first",
                    )),
            )
            .when_some(self.model.review.clone(), |col, review| {
                col.child(
                    card()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex()
                                .gap(px(24.))
                                .flex_wrap()
                                .child(metric("GROUPS", review.groups.to_string()))
                                .child(metric("COPIES", review.copies.to_string()))
                                .child(metric("PREVIEWS", review.thumbs_ok.to_string()))
                                .child(metric("UNAVAILABLE", review.thumbs_missing.to_string())),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(MUTED_TEXT))
                                .child(format!("Page: {}", review.html)),
                        )
                        .child(div().text_size(px(12.)).text_color(rgb(MUTED_TEXT)).child(
                            format!("Save approved decisions as: {}", review.decisions_path),
                        )),
                )
            })
    }

    fn render_history(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut content =
            div()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .id("scroll-2")
                .overflow_y_scroll()
                .p(px(GRID_PADDING))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(18.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(ON_SURFACE))
                                .child("Journal history"),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(8.))
                                .child(button("undo-request", "UNDO...", false).on_click(
                                    cx.listener(|this, ev, window, cx| {
                                        this.ask_confirm(ConfirmAction::Undo, ev, window, cx)
                                    }),
                                ))
                                .child(
                                    button("refresh-history", "REFRESH", false)
                                        .on_click(cx.listener(Self::refresh_worker)),
                                ),
                        ),
                )
                .when(self.model.confirm == Some(ConfirmAction::Undo), |col| {
                    col.child(confirm_panel(
                        ConfirmAction::Undo,
                        cx.listener(Self::confirm_action),
                        cx.listener(Self::cancel_confirm),
                    ))
                })
                .when_some(self.model.undo.clone(), |col, undo| {
                    col.child(card().child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(MUTED_TEXT))
                        .child(format!(
                            "Last undo: restored {}, removed {}, skipped {}, {} errors in {} ms",
                            undo.restored, undo.removed, undo.skipped, undo.errors, undo.elapsed_ms
                        )),
                ))
                })
                .child(
                    card()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(MUTED_TEXT))
                                .child(format!(
                                    "{} journal entries (newest first)",
                                    self.model.history.len()
                                )),
                        )
                        .children(if self.model.history.is_empty() {
                            vec![
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(MUTED_TEXT))
                                    .child("No operations yet")
                                    .into_any_element(),
                            ]
                        } else {
                            self.model
                                .history
                                .iter()
                                .take(150)
                                .map(|entry| {
                                    let status_color = match entry.status.as_str() {
                                        "ok" => 0x1B5E20,
                                        "failed" => ERROR,
                                        "restored" => 0x6D4C41,
                                        _ => MUTED_TEXT,
                                    };
                                    div()
                                        .id(("history-row", entry.id as usize))
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.))
                                        .pb(px(8.))
                                        .border_b_1()
                                        .border_color(rgb(DIVIDER))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .child(
                                                    div()
                                                        .text_size(px(12.))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(rgb(ON_SURFACE))
                                                        .child(format!(
                                                            "{} · {}",
                                                            entry.op, entry.kind
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(10.))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(rgb(status_color))
                                                        .child(entry.status.to_ascii_uppercase()),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(rgb(MUTED_TEXT))
                                                .truncate()
                                                .child(format!("{} -> {}", entry.src, entry.dst)),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.))
                                                .text_color(rgb(MUTED_TEXT))
                                                .child(format!("{} · {}", entry.ts, entry.hash)),
                                        )
                                        .into_any_element()
                                })
                                .collect()
                        }),
                );
        content = content.child(div().h(px(8.)));
        content
    }

    fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let path_row = |label: &'static str, value: &Path| {
            div()
                .flex()
                .gap(px(12.))
                .child(
                    div()
                        .w(px(96.))
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(MUTED_TEXT))
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .text_size(px(12.))
                        .text_color(rgb(ON_SURFACE))
                        .child(value.display().to_string()),
                )
        };
        div()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .id("scroll-3")
            .overflow_y_scroll()
            .p(px(GRID_PADDING))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .text_size(px(18.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(ON_SURFACE))
                    .child("Settings"),
            )
            .child(
                card().flex().flex_col().gap(px(10.)).child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(PRIMARY))
                        .child("DATE GRANULARITY"),
                ).child(
                    div()
                        .flex()
                        .gap(px(4.))
                        .children(GranularityChoice::ALL.into_iter().enumerate().map(|(index, choice)| {
                            let active = self.model.granularity == choice;
                            div()
                                .id(("granularity", index))
                                .px(px(14.))
                                .py(px(8.))
                                .rounded(px(RADIUS))
                                .cursor_pointer()
                                .bg(if active { rgb(PRIMARY) } else { rgb(SURFACE_VARIANT) })
                                .text_color(if active { rgb(ON_PRIMARY) } else { rgb(ON_SURFACE) })
                                .text_size(px(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .on_click(cx.listener(move |this, _, _, cx| this.set_granularity(choice, cx)))
                                .child(choice.label())
                        })),
                ),
            )
            .child(
                card().flex().flex_col().gap(px(8.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(PRIMARY))
                            .child("FOLDERS"),
                    )
                    .child(path_row("ROOT", &self.model.root))
                    .child(path_row("OUTPUT", &self.model.out_dir))
                    .child(path_row("DATA", &self.model.data_dir))
                    .child(path_row("CACHE", &self.model.cache_dir))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                button("choose-root", "CHOOSE ROOT", true)
                                    .on_click(cx.listener(Self::open_picker)),
                            )
                            .child(
                                button("reload-library", "RESCAN LIBRARY", false)
                                    .on_click(cx.listener(Self::reload_library)),
                            ),
                    ),
            )
            .child(
                card().flex().flex_col().gap(px(6.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(PRIMARY))
                            .child("POLICY"),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED_TEXT))
                            .child("Dry-run default; apply moves need explicit confirmation. Review-only matches need approval in the generated review page. No cloud/network, no semantic model UI in v1."),
                    ),
            )
    }

    fn render_library(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport_width = window.viewport_size().width.as_f32();
        let columns = grid_columns(viewport_width);
        let rows = grid_rows(self.filtered.len(), columns);
        let view = cx.entity();
        let items = self.items.clone();
        let filtered = self.filtered.clone();
        let cache = self.cache.clone();
        let selected = self.selected;
        let tabs = div()
            .h(px(TAB_HEIGHT))
            .w_full()
            .px(px(GRID_PADDING))
            .flex()
            .items_end()
            .gap(px(4.))
            .bg(rgb(SURFACE))
            .children(
                MediaFilter::ALL
                    .into_iter()
                    .enumerate()
                    .map(|(index, filter)| {
                        let active = self.filter == filter;
                        div()
                            .id(("library-tab", index))
                            .h_full()
                            .px(px(16.))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .border_b_2()
                            .when(active, |tab| tab.border_color(rgb(PRIMARY)))
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if active {
                                rgb(PRIMARY)
                            } else {
                                rgb(MUTED_TEXT)
                            })
                            .hover(|style| style.bg(rgb(SURFACE_VARIANT)))
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.set_filter(filter, cx)),
                            )
                            .child(filter.label())
                    }),
            );
        let summary = div().px(px(GRID_PADDING)).pt(px(12.)).pb(px(4.)).child(
            card().child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED_TEXT))
                            .child(format!(
                                "{} shown · {} loaded · {} found (max {})",
                                self.filtered.len(),
                                self.items.len(),
                                self.total_found,
                                DEFAULT_LIMIT
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(PRIMARY))
                            .child(format!("{} cols · {} rows", columns, rows)),
                    ),
            ),
        );
        let mut content = div()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .flex()
            .flex_col()
            .child(tabs)
            .child(summary);
        if rows == 0 {
            content = content.child(
                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        card()
                            .max_w(px(520.))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(ON_SURFACE))
                                    .child("No supported images in this folder"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(MUTED_TEXT))
                                    .child(self.model.root.display().to_string()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(MUTED_TEXT))
                                    .child("Use Library or Settings to choose another root."),
                            ),
                    ),
            );
        } else {
            content = content.child(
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
                                    .px(px(GRID_PADDING))
                                    .pb(px(12.))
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
        content
    }

    fn render_status_bar(&self, columns: usize) -> impl IntoElement {
        let detail = match self.selected {
            Some(index) => self
                .items
                .get(index)
                .map(|item| item.path.display().to_string())
                .unwrap_or_default(),
            None => format!("root: {}", self.model.root.display()),
        };
        div()
            .h(px(36.))
            .w_full()
            .px(px(GRID_PADDING))
            .flex()
            .items_center()
            .justify_between()
            .bg(rgb(SURFACE))
            .border_t_1()
            .border_color(rgb(DIVIDER))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .pr(px(16.))
                    .text_size(px(12.))
                    .text_color(rgb(MUTED_TEXT))
                    .child(detail),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(PRIMARY))
                    .child(if self.model.ready {
                        format!(
                            "ready · {} cols · data {}",
                            columns,
                            self.model.data_dir.display()
                        )
                    } else {
                        "engine offline".into()
                    }),
            )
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
    let border_color = if selected { rgb(PRIMARY) } else { rgb(SURFACE) };
    div()
        .id(("tile", index))
        .flex_1()
        .h(px(TILE_HEIGHT - 12.))
        .flex()
        .flex_col()
        .bg(rgb(SURFACE))
        .rounded(px(RADIUS))
        .border_2()
        .border_color(border_color)
        .shadow_sm()
        .overflow_hidden()
        .cursor_pointer()
        .hover(|style| style.shadow_md().bg(rgb(SURFACE_VARIANT)))
        .on_click(move |_, _, cx| {
            view.update(cx, |this, cx| this.select(index, cx));
        })
        .child(
            div()
                .flex_1()
                .w_full()
                .overflow_hidden()
                .bg(rgb(THUMB_PLACEHOLDER))
                .child(
                    img(item.path)
                        .image_cache(&cache)
                        .size_full()
                        .object_fit(ObjectFit::Cover),
                ),
        )
        .child(
            div()
                .h(px(28.))
                .px(px(8.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_size(px(11.))
                        .text_color(rgb(ON_SURFACE))
                        .child(name),
                )
                .child(
                    div()
                        .text_size(px(9.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(MUTED_TEXT))
                        .child(extension),
                ),
        )
}

impl Render for GalleryApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let columns = grid_columns(window.viewport_size().width.as_f32());
        let content: AnyElement = if !self.model.ready && self.model.busy.is_none() {
            self.render_engine_gate(cx).into_any_element()
        } else if let Some(progress) = self.model.busy.clone() {
            self.render_progress(&progress, cx).into_any_element()
        } else {
            match self.model.screen {
                Screen::Library => self.render_library(window, cx).into_any_element(),
                Screen::Overview => self.render_overview(cx).into_any_element(),
                Screen::Plan => self.render_plan(cx).into_any_element(),
                Screen::History => self.render_history(cx).into_any_element(),
                Screen::Settings => self.render_settings(cx).into_any_element(),
            }
        };
        let mut layout = div()
            .size_full()
            .flex()
            .flex_col()
            .font_family("Roboto")
            .bg(rgb(BACKGROUND))
            .text_color(rgb(ON_BACKGROUND))
            .child(self.render_app_bar())
            .child(self.render_nav(cx));
        if self.model.ready && self.model.busy.is_none() {
            layout = layout.child(self.render_banner(cx));
        }
        layout.child(content).child(self.render_status_bar(columns))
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
        "sift-gpui: loaded {} of {} images from {} (Material Design 2 desktop MVP)",
        library.items.len(),
        library.total_found,
        library.root.display()
    );
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            install_md2_theme(cx);
            let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("sift desktop · Material Design 2".into()),
                    ..Default::default()
                }),
                app_id: Some("sift-gpui".into()),
                window_min_size: Some(size(px(720.), px(540.))),
                ..Default::default()
            };
            let library = library.clone();
            let config = config.clone();
            gpui_kit::open_window(options, cx, move |_window, cx| {
                let library = library.clone();
                let config = config.clone();
                cx.new(move |cx| GalleryApp::new(config.clone(), library.clone(), cx))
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
