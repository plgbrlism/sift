#![cfg(target_os = "linux")]

use anyhow::Result;
use directories::{ProjectDirs, UserDirs};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, Theme};
use gpui_kit::prelude::*;
use gpui_kit::{
    Animation, AnimationExt, AnyElement, App, Bounds, ClickEvent, Context, Entity, FocusHandle,
    Focusable, FontWeight, ImageCache, ImageCacheError, ImageCacheItem, IntoElement, KeyBinding,
    ListAlignment, ListOffset, ListState, ObjectFit, ParentElement, PathPromptOptions, Render,
    RenderImage, Resource, SharedString, Styled, Subscription, TitlebarOptions, Window,
    WindowAppearance, WindowBounds, WindowOptions, div, hash, img, list, px, relative, rgb, rgba,
    size,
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
use sift_gpui::settings::{ThemeSetting, TileDensity, UiSettings};
use sift_gpui::thumbs::ThumbnailStore;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

use sift_gpui::design::{
    GRID_GAP, GRID_PADDING, HEADER_HEIGHT, Palette, RADIUS, SIDEBAR_COLLAPSED_WIDTH, SIDEBAR_WIDTH,
    TAB_HEIGHT, active, set_active,
};
use sift_gpui::library::{
    BentoBand, DEFAULT_LIMIT, ExpandedTile, Library, MediaFilter, MediaItem, aspect_orientation,
    bento_bands_expanded, expanded_span_for_aspect, filtered_indices, filtered_indices_query,
    grid_columns_for, probe_image_dimensions, scan_media,
};

gpui_kit::actions!(
    sift_desktop,
    [
        ToggleSidebar,
        ToggleTheme,
        FocusSearch,
        OpenSettings,
        RescanApp,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        ToggleDetails,
        CloseOverlay
    ]
);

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

pub fn apply_component_theme(palette: Palette, cx: &mut App) {
    Theme::update(cx, |theme| {
        theme.font_family = ui_font().to_string().into();
        theme.font_size = px(14.);
        theme.radius = px(RADIUS);
        theme.radius_lg = px(RADIUS);
        theme.focus_ring = false;
        theme.colors.primary = rgb(palette.primary).into();
        theme.colors.primary_active = rgb(palette.primary_active).into();
        theme.colors.primary_hover = rgb(palette.primary_hover).into();
        theme.colors.primary_foreground = rgb(palette.on_primary).into();
        theme.colors.secondary = rgb(palette.secondary_container).into();
        theme.colors.secondary_active = rgb(palette.primary_container).into();
        theme.colors.secondary_hover = rgb(palette.primary_container).into();
        theme.colors.secondary_foreground = rgb(palette.on_primary_container).into();
        theme.colors.background = rgb(palette.surface).into();
        theme.colors.foreground = rgb(palette.on_surface).into();
        theme.colors.border = rgb(palette.outline_variant).into();
        theme.colors.muted = rgb(palette.surface_container).into();
        theme.colors.muted_foreground = rgb(palette.on_surface_variant).into();
        theme.colors.accent = rgb(palette.primary_container).into();
        theme.colors.accent_foreground = rgb(palette.on_primary_container).into();
        theme.colors.danger = rgb(palette.error).into();
        theme.colors.danger_active = rgb(palette.error).into();
        theme.colors.danger_hover = rgb(palette.error_container).into();
        theme.colors.danger_foreground = rgb(palette.on_error).into();
        theme.colors.ring = rgb(palette.primary).into();
        theme.colors.caret = rgb(palette.primary).into();
        theme.colors.popover = rgb(palette.surface_container_lowest).into();
        theme.colors.popover_foreground = rgb(palette.on_surface).into();
        theme.colors.list = rgb(palette.surface_container_lowest).into();
        theme.colors.list_hover = rgb(palette.surface_container_low).into();
        theme.colors.list_active = rgb(palette.surface_container).into();
        theme.colors.input = rgb(palette.outline_variant).into();
    });
}

pub fn install_theme(cx: &mut App) {
    apply_component_theme(Palette::light(), cx);
}

fn effective_dark(setting: ThemeSetting, window: &Window) -> bool {
    match setting {
        ThemeSetting::Light => false,
        ThemeSetting::Dark => true,
        ThemeSetting::System => matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    }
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
                .bg(rgb(active().primary))
                .text_color(rgb(active().on_primary))
                .hover(|style| style.bg(rgb(active().primary_hover)))
        })
        .when(matches!(kind, ButtonKind::Secondary), |button| {
            button
                .bg(rgb(active().surface_container_lowest))
                .text_color(rgb(active().on_surface))
                .border_1()
                .border_color(rgb(active().outline_variant))
                .hover(|style| style.bg(rgb(active().surface_container_high)))
        })
        .when(matches!(kind, ButtonKind::Ghost), |button| {
            button
                .bg(rgb(active().surface))
                .text_color(rgb(active().primary))
                .hover(|style| style.bg(rgb(active().primary_container)))
        })
        .when(matches!(kind, ButtonKind::Danger), |button| {
            button
                .bg(rgb(active().error))
                .text_color(rgb(active().on_error))
                .hover(|style| style.opacity(0.9))
        })
        .when(matches!(kind, ButtonKind::DangerOutline), |button| {
            button
                .bg(rgb(active().surface_container_lowest))
                .text_color(rgb(active().error))
                .border_1()
                .border_color(rgb(active().error))
                .hover(|style| style.bg(rgb(active().error_container)))
        })
        .child(label)
}

fn icon_button(
    id: &'static str,
    icon: IconName,
    label: &'static str,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .size(px(34.))
        .rounded(px(RADIUS))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_color(rgb(active().on_surface_variant))
        .hover(|style| style.bg(rgb(active().surface_container_high)))
        .aria_label(label)
        .child(Icon::new(icon).size(px(18.)))
}

fn section_card() -> gpui_kit::Div {
    div()
        .w_full()
        .bg(rgb(active().surface_container_lowest))
        .border_1()
        .border_color(rgb(active().outline_variant))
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
                .text_color(rgb(active().on_surface_variant))
                .child(label),
        )
        .child(
            div()
                .text_size(px(22.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(active().on_surface))
                .child(value),
        )
}

fn helper_text(text: impl Into<SharedString>) -> impl IntoElement {
    div()
        .text_size(px(13.))
        .text_color(rgb(active().on_surface_variant))
        .child(text.into())
}

fn section_heading(text: &'static str) -> impl IntoElement {
    div()
        .text_size(px(15.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(active().on_surface))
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
    let palette = active();
    match status {
        "ok" => ("Done", palette.success),
        "failed" => ("Failed", palette.error),
        "restored" => ("Restored", palette.tertiary),
        _ => ("Pending", palette.warning),
    }
}

fn modal_overlay(content: impl IntoElement) -> impl IntoElement {
    let card = div()
        .w(px(460.))
        .max_w(relative(0.9))
        .bg(rgb(active().surface_container_lowest))
        .border_1()
        .border_color(rgb(active().outline_variant))
        .rounded(px(RADIUS))
        .shadow_lg()
        .p(px(24.))
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(content)
        .with_animation(
            "sift-modal-card",
            Animation::new(Duration::from_millis(120)),
            |element, t| element.opacity(t),
        );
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
        .child(card)
}

const GRID_TRANSITION: Duration = Duration::from_millis(220);
const GRID_TOOLBAR_HEIGHT: f32 = 56.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct TileRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

struct GridTransition {
    started: Instant,
    duration: Duration,
    from_bands: Rc<Vec<BentoBand>>,
    to_bands: Rc<Vec<BentoBand>>,
    from_scroll: f32,
    to_scroll: f32,
    from_selected: Option<usize>,
    to_selected: Option<usize>,
    columns: usize,
    cell: f32,
    gap: f32,
    view_height: f32,
}

fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn lerp_rect(from: TileRect, to: TileRect, t: f32) -> TileRect {
    TileRect {
        x: from.x + (to.x - from.x) * t,
        y: from.y + (to.y - from.y) * t,
        w: from.w + (to.w - from.w) * t,
        h: from.h + (to.h - from.h) * t,
    }
}

fn file_mtime_nanos(path: &Path) -> u128 {
    std::fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
        .unwrap_or(0)
}

fn grid_thumb_size(expanded: bool, width: f32) -> u32 {
    if !expanded {
        256
    } else if width > 1024.0 {
        1536
    } else {
        1024
    }
}

fn tile_rect(bands: &[BentoBand], cell: f32, gap: f32, item_index: usize) -> Option<TileRect> {
    let mut band_top = 0.0;
    for band in bands {
        for tile in &band.tiles {
            if tile.item_index == item_index {
                return Some(TileRect {
                    x: GRID_PADDING + tile.col as f32 * (cell + gap),
                    y: band_top + tile.row as f32 * (cell + gap),
                    w: tile.cols as f32 * cell + (tile.cols - 1) as f32 * gap,
                    h: tile.rows as f32 * cell + (tile.rows - 1) as f32 * gap,
                });
            }
        }
        band_top += band.rows as f32 * (cell + gap);
    }
    None
}

fn collect_visible_items(
    bands: &[BentoBand],
    cell: f32,
    gap: f32,
    scroll: f32,
    view_height: f32,
    out: &mut HashSet<usize>,
) {
    let top = scroll - view_height;
    let bottom = scroll + 2.0 * view_height;
    let mut band_top = 0.0;
    for band in bands {
        let band_height = band.rows as f32 * (cell + gap);
        if band_top + band_height >= top && band_top <= bottom {
            for tile in &band.tiles {
                let y = band_top + tile.row as f32 * (cell + gap);
                let h = tile.rows as f32 * cell + (tile.rows - 1) as f32 * gap;
                if y + h >= top && y <= bottom {
                    out.insert(tile.item_index);
                }
            }
        }
        band_top += band_height;
    }
}

fn pixel_scroll_offset(list: &ListState, bands: &[BentoBand], cell: f32, gap: f32) -> f32 {
    let logical = list.logical_scroll_top();
    let mut y = 0.0;
    for (index, band) in bands.iter().enumerate() {
        if index >= logical.item_ix {
            break;
        }
        y += band.rows as f32 * (cell + gap);
    }
    if let Some(band) = bands.get(logical.item_ix) {
        let band_height = band.rows as f32 * (cell + gap);
        y += logical.offset_in_item.as_f32().clamp(0.0, band_height);
    }
    y
}

fn list_offset_for_scroll(bands: &[BentoBand], cell: f32, gap: f32, scroll: f32) -> ListOffset {
    let mut top = 0.0;
    for (index, band) in bands.iter().enumerate() {
        let height = band.rows as f32 * (cell + gap);
        if scroll < top + height || index + 1 == bands.len() {
            return ListOffset {
                item_ix: index,
                offset_in_item: px((scroll - top).clamp(0.0, height)),
            };
        }
        top += height;
    }
    ListOffset {
        item_ix: 0,
        offset_in_item: px(0.),
    }
}

fn expanded_scroll_target(
    bands: &[BentoBand],
    expanded_pos: Option<usize>,
    fallback_scroll: f32,
    cell: f32,
    gap: f32,
    view_height: f32,
) -> f32 {
    let total: f32 = bands
        .iter()
        .map(|band| band.rows as f32 * (cell + gap))
        .sum();
    let max_scroll = (total - view_height).max(0.0);
    let Some(expanded_pos) = expanded_pos else {
        return fallback_scroll.clamp(0.0, max_scroll);
    };
    let mut top = 0.0;
    for band in bands {
        let height = band.rows as f32 * (cell + gap);
        if band
            .tiles
            .iter()
            .any(|tile| tile.item_index == expanded_pos)
        {
            let target = if height >= view_height {
                top
            } else {
                top + height / 2.0 - view_height / 2.0
            };
            return target.clamp(0.0, max_scroll);
        }
        top += height;
    }
    fallback_scroll.clamp(0.0, max_scroll)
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
    _appearance_sub: Subscription,
    settings: UiSettings,
    settings_path: PathBuf,
    palette: Palette,
    is_dark: bool,
    thumbs: ThumbnailStore,
    focus_handle: FocusHandle,
    grid_list: ListState,
    grid_list_key: Option<(usize, usize, Option<usize>, usize, usize, u32)>,
    bento_cache: Option<BentoCache>,
    transition: Option<GridTransition>,
    image_dims: HashMap<(PathBuf, u128), Option<(u32, u32)>>,
}

struct BentoCache {
    key: (usize, usize, Option<usize>, usize, usize),
    bands: Rc<Vec<BentoBand>>,
    columns: usize,
    cell: f32,
    gap: f32,
    view_height: f32,
}

impl GalleryApp {
    pub fn new(
        config: CoreConfig,
        library: Library,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings_path = config.data_dir.join("ui.settings.json");
        let settings = UiSettings::load(&settings_path);
        let is_dark = effective_dark(settings.theme, window);
        let palette = if is_dark {
            Palette::dark()
        } else {
            Palette::light()
        };
        set_active(palette);
        apply_component_theme(palette, cx);
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        let appearance_sub = cx.observe_window_appearance(window, |this, window, cx| {
            if this.settings.theme == ThemeSetting::System {
                this.refresh_palette(window, cx);
            }
        });
        let mut model = AppModel::new(
            library.root.clone(),
            config.out_dir.clone(),
            config.data_dir.clone(),
            config.cache_dir.clone(),
        );
        model.screen = settings.last_screen;
        let thumbs = ThumbnailStore::new(config.cache_dir.clone());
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
            _appearance_sub: appearance_sub,
            settings,
            settings_path,
            palette,
            is_dark,
            thumbs,
            focus_handle,
            grid_list: ListState::new(0, ListAlignment::Top, px(600.)),
            grid_list_key: None,
            bento_cache: None,
            transition: None,
            image_dims: HashMap::new(),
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
                if alive
                    && this
                        .update(cx, |app, cx| {
                            if app.thumbs.take_completed() > 0 {
                                cx.notify();
                            }
                        })
                        .is_err()
                {
                    alive = false;
                }
            }
        })
        .detach();
        app
    }

    fn refresh_palette(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.is_dark = effective_dark(self.settings.theme, window);
        self.palette = if self.is_dark {
            Palette::dark()
        } else {
            Palette::light()
        };
        set_active(self.palette);
        apply_component_theme(self.palette, cx);
        cx.refresh_windows();
        cx.notify();
    }

    fn persist_settings(&mut self) {
        if let Err(err) = self.settings.save(&self.settings_path) {
            self.model.error = Some(UiError::new(
                "settings",
                format!("Cannot save settings: {err}"),
            ));
        }
    }

    fn navigate(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.transition = None;
        self.model.navigate(screen);
        self.settings.last_screen = screen;
        self.persist_settings();
        cx.notify();
    }

    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.settings.sidebar_open = !self.settings.sidebar_open;
        self.persist_settings();
        cx.notify();
    }

    fn set_theme_setting(
        &mut self,
        theme: ThemeSetting,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.theme = theme;
        self.refresh_palette(window, cx);
        self.persist_settings();
    }

    fn cycle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = if self.is_dark {
            ThemeSetting::Light
        } else {
            ThemeSetting::Dark
        };
        self.set_theme_setting(next, window, cx);
    }

    fn set_tile_density(&mut self, density: TileDensity, cx: &mut Context<Self>) {
        self.settings.tile_density = density;
        self.persist_settings();
        cx.notify();
    }

    fn toggle_details(&mut self, cx: &mut Context<Self>) {
        self.settings.details_open = !self.settings.details_open;
        self.persist_settings();
        cx.notify();
    }

    fn image_dimensions_for_item(&mut self, item_index: usize) -> Option<(u32, u32)> {
        let path = self.items.get(item_index)?.path.clone();
        let key = (path.clone(), file_mtime_nanos(&path));
        if let Some(dims) = self.image_dims.get(&key) {
            return *dims;
        }
        let dims = self
            .thumbs
            .dimensions(&path)
            .or_else(|| probe_image_dimensions(&path));
        self.image_dims.insert(key, dims);
        dims
    }

    fn image_aspect(&mut self, item_index: usize) -> Option<f32> {
        self.image_dimensions_for_item(item_index)
            .map(|(width, height)| width as f32 / height.max(1) as f32)
    }

    fn cached_image_dimensions(&self, path: &Path) -> Option<(u32, u32)> {
        let key = (path.to_path_buf(), file_mtime_nanos(path));
        self.image_dims
            .get(&key)
            .copied()
            .flatten()
            .or_else(|| self.thumbs.dimensions(path))
    }

    fn toggle_tile(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.transition.is_some() {
            return;
        }
        let Some((from_bands, columns, cell, gap, view_height)) =
            self.bento_cache.as_ref().map(|cache| {
                (
                    cache.bands.clone(),
                    cache.columns,
                    cache.cell,
                    cache.gap,
                    cache.view_height,
                )
            })
        else {
            self.selected = if self.selected == Some(index) {
                None
            } else {
                Some(index)
            };
            cx.notify();
            return;
        };
        let from_selected = self.selected;
        let from_scroll = pixel_scroll_offset(&self.grid_list, &from_bands, cell, gap);
        let to_selected = if from_selected == Some(index) {
            None
        } else {
            Some(index)
        };
        let selected_pos = to_selected
            .and_then(|selected| self.filtered.iter().position(|&item| item == selected));
        let aspect = to_selected.and_then(|selected| self.image_aspect(selected));
        let (span_cols, span_rows) =
            expanded_span_for_aspect(columns, view_height, cell, gap, aspect);
        let expanded = selected_pos.map(|item_index| ExpandedTile {
            item_index,
            cols: span_cols,
            rows: span_rows,
        });
        let to_bands = Rc::new(bento_bands_expanded(self.filtered.len(), columns, expanded));
        let to_scroll =
            expanded_scroll_target(&to_bands, selected_pos, from_scroll, cell, gap, view_height);
        self.selected = to_selected;
        self.bento_cache = Some(BentoCache {
            key: (
                self.filtered.len(),
                columns,
                selected_pos,
                span_cols,
                span_rows,
            ),
            bands: to_bands.clone(),
            columns,
            cell,
            gap,
            view_height,
        });
        self.transition = Some(GridTransition {
            started: Instant::now(),
            duration: GRID_TRANSITION,
            from_bands,
            to_bands,
            from_scroll,
            to_scroll,
            from_selected,
            to_selected,
            columns,
            cell,
            gap,
            view_height,
        });
        self.spawn_transition_ticker(cx);
        cx.notify();
    }

    fn spawn_transition_ticker(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                let keep = this
                    .update(cx, |app, cx| {
                        let Some(transition) = &app.transition else {
                            return false;
                        };
                        if transition.started.elapsed() >= transition.duration {
                            app.transition = None;
                            cx.notify();
                            false
                        } else {
                            cx.notify();
                            true
                        }
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    fn on_action_toggle_sidebar(
        &mut self,
        _: &ToggleSidebar,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_sidebar(cx);
    }

    fn on_action_toggle_theme(
        &mut self,
        _: &ToggleTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cycle_theme(window, cx);
    }

    fn on_action_focus_search(
        &mut self,
        _: &FocusSearch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.navigate(Screen::Library, cx);
        self.search_input
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx);
    }

    fn on_action_open_settings(
        &mut self,
        _: &OpenSettings,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.navigate(Screen::Settings, cx);
    }

    fn on_action_rescan(&mut self, _: &RescanApp, window: &mut Window, cx: &mut Context<Self>) {
        self.reload_library(&ClickEvent::default(), window, cx);
    }

    fn on_action_zoom_in(&mut self, _: &ZoomIn, _: &mut Window, cx: &mut Context<Self>) {
        let next = self.settings.tile_density.next();
        self.set_tile_density(next, cx);
    }

    fn on_action_zoom_out(&mut self, _: &ZoomOut, _: &mut Window, cx: &mut Context<Self>) {
        let prev = self.settings.tile_density.prev();
        self.set_tile_density(prev, cx);
    }

    fn on_action_zoom_reset(&mut self, _: &ZoomReset, _: &mut Window, cx: &mut Context<Self>) {
        self.set_tile_density(TileDensity::Medium, cx);
    }

    fn on_action_toggle_details(
        &mut self,
        _: &ToggleDetails,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_details(cx);
    }

    fn on_action_close_overlay(
        &mut self,
        _: &CloseOverlay,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.transition.is_some() {
            return;
        }
        if self.model.confirm.is_some() {
            self.model.clear_confirm();
        } else if self.model.error.is_some() {
            self.model.clear_error();
        } else if let Some(selected) = self.selected {
            self.toggle_tile(selected, cx);
            return;
        }
        cx.notify();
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
        self.transition = None;
        let query = self.search_input.read(cx).value();
        self.filtered = Rc::new(filtered_indices_query(
            &self.items,
            self.filter,
            query.as_ref(),
        ));
        if let Some(selected) = self.selected
            && !self.filtered.contains(&selected)
        {
            self.selected = None;
        }
    }

    fn set_filter(&mut self, filter: MediaFilter, cx: &mut Context<Self>) {
        if self.filter == filter {
            return;
        }
        self.filter = filter;
        self.recompute_filtered(cx);
        cx.notify();
    }

    fn apply_library(&mut self, library: Library, cx: &mut Context<Self>) {
        self.total_found = library.total_found;
        self.items = Rc::new(library.items);
        self.selected = None;
        self.image_dims.clear();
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
        let open = self.settings.sidebar_open;
        let target_width = if open {
            SIDEBAR_WIDTH
        } else {
            SIDEBAR_COLLAPSED_WIDTH
        };
        let start_width = if open {
            SIDEBAR_COLLAPSED_WIDTH
        } else {
            SIDEBAR_WIDTH
        };
        let content_width = target_width;
        let palette = active();
        let nav = Screen::ALL.into_iter().enumerate().map(|(index, screen)| {
            let selected_nav = self.model.screen == screen;
            let icon = match screen {
                Screen::Library => IconName::Images,
                Screen::Overview => IconName::LayoutGrid,
                Screen::Plan => IconName::ListChecks,
                Screen::History => IconName::Clock,
                Screen::Settings => IconName::Settings,
            };
            let text_color = if selected_nav {
                palette.on_primary_container
            } else {
                palette.on_surface_variant
            };
            div()
                .id(("nav", index))
                .when(open, |item| {
                    item.h(px(40.))
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                })
                .when(!open, |item| {
                    item.size(px(40.))
                        .mx(px(8.))
                        .flex()
                        .items_center()
                        .justify_center()
                })
                .rounded(px(RADIUS))
                .cursor_pointer()
                .text_color(rgb(text_color))
                .aria_label(screen.label())
                .aria_selected(selected_nav)
                .when(selected_nav, |item| item.bg(rgb(palette.primary_container)))
                .when(!selected_nav, |item| {
                    item.hover(|style| style.bg(rgb(palette.surface_container_high)))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.navigate(screen, cx);
                }))
                .child(Icon::new(icon).size(px(18.)).text_color(rgb(text_color)))
                .when(open, |item| {
                    item.child(
                        div()
                            .text_size(px(14.))
                            .font_weight(if selected_nav {
                                FontWeight::MEDIUM
                            } else {
                                FontWeight::NORMAL
                            })
                            .child(screen.label()),
                    )
                })
        });
        let inner = div()
            .w(px(content_width))
            .h_full()
            .bg(rgb(palette.surface_container_low))
            .border_r_1()
            .border_color(rgb(palette.outline_variant))
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(HEADER_HEIGHT))
                    .when(open, |brand| brand.px(px(20.)))
                    .when(!open, |brand| brand.justify_center())
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .size(px(28.))
                            .rounded(px(RADIUS))
                            .bg(rgb(palette.primary))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(15.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(palette.on_primary))
                            .child("s"),
                    )
                    .when(open, |brand| {
                        brand.child(
                            div()
                                .text_size(px(18.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(palette.on_surface))
                                .child("sift"),
                        )
                    }),
            )
            .child(
                div()
                    .px(px(if open { 12. } else { 0. }))
                    .pt(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .children(nav),
            )
            .child(div().flex_1())
            .when(open, |sidebar| {
                sidebar.child(
                    div()
                        .px(px(20.))
                        .pb(px(16.))
                        .text_size(px(11.))
                        .text_color(rgb(palette.on_surface_variant))
                        .child("Ctrl+B hides this bar"),
                )
            });
        div()
            .h_full()
            .flex_shrink_0()
            .overflow_hidden()
            .with_animation(
                if open {
                    "sidebar-width-open"
                } else {
                    "sidebar-width-closed"
                },
                Animation::new(Duration::from_millis(180)),
                move |element, t| element.w(px(start_width + (target_width - start_width) * t)),
            )
            .child(inner)
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (icon, label) = if self.settings.sidebar_open {
            (IconName::PanelLeftClose, "Hide sidebar")
        } else {
            (IconName::PanelLeftOpen, "Show sidebar")
        };
        let theme_icon = if self.is_dark {
            IconName::Sun
        } else {
            IconName::Moon
        };
        div()
            .h(px(HEADER_HEIGHT))
            .w_full()
            .px(px(16.))
            .flex()
            .items_center()
            .gap(px(8.))
            .bg(rgb(active().surface))
            .border_b_1()
            .border_color(rgb(active().outline_variant))
            .child(
                icon_button("toggle-sidebar", icon, label)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
            )
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(active().on_surface))
                    .child(self.model.screen.label()),
            )
            .child(div().flex_1())
            .child(
                icon_button("toggle-theme", theme_icon, "Switch light or dark theme")
                    .on_click(cx.listener(|this, _, window, cx| this.cycle_theme(window, cx))),
            )
    }

    fn render_banners(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut col = div().flex().flex_col();
        if let Some(err) = &self.model.error {
            col = col.child(
                div()
                    .px(px(24.))
                    .py(px(10.))
                    .bg(rgb(active().error_container))
                    .text_color(rgb(active().on_error_container))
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
                                    .text_color(rgb(active().error))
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
                    .bg(rgb(active().surface_container_low))
                    .text_size(px(12.))
                    .text_color(rgb(active().on_surface_variant))
                    .child(result.clone()),
            );
        }
        if let Some(note) = &self.model.recovery_note {
            col = col.child(
                div()
                    .px(px(24.))
                    .py(px(8.))
                    .text_size(px(12.))
                    .text_color(rgb(active().on_surface_variant))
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
            .bg(rgb(active().surface_container_lowest))
            .border_1()
            .border_color(rgb(active().outline_variant))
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
                    .text_color(rgb(active().on_surface))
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
        let sidebar_width = if self.settings.sidebar_open {
            SIDEBAR_WIDTH
        } else {
            SIDEBAR_COLLAPSED_WIDTH
        };
        let details_width = if self.settings.details_open {
            264.0
        } else {
            0.0
        };
        let content_width =
            (window.viewport_size().width.as_f32() - sidebar_width - details_width).max(320.0);
        let density = self.settings.tile_density;
        let columns = grid_columns_for(content_width, density.base_width());
        let usable =
            (content_width - 2.0 * GRID_PADDING - GRID_GAP * (columns - 1) as f32).max(64.0);
        let cell = (usable / columns as f32).max(48.0);
        let gap = GRID_GAP;
        let grid_view_height =
            (window.viewport_size().height.as_f32() - HEADER_HEIGHT - GRID_TOOLBAR_HEIGHT)
                .max(220.0);
        if self.transition.as_ref().is_some_and(|transition| {
            transition.columns != columns
                || (transition.cell - cell).abs() > 0.5
                || (transition.gap - gap).abs() > 0.01
                || (transition.view_height - grid_view_height).abs() > 0.5
                || transition.started.elapsed() >= transition.duration
        }) {
            self.transition = None;
        }
        let selected_pos = self
            .selected
            .and_then(|selected| self.filtered.iter().position(|&index| index == selected));
        let aspect = self
            .selected
            .and_then(|selected| self.image_aspect(selected));
        let (span_cols, span_rows) =
            expanded_span_for_aspect(columns, grid_view_height, cell, gap, aspect);
        let expanded = selected_pos.map(|item_index| ExpandedTile {
            item_index,
            cols: span_cols,
            rows: span_rows,
        });
        let key = (
            self.filtered.len(),
            columns,
            selected_pos,
            span_cols,
            span_rows,
        );
        if self
            .bento_cache
            .as_ref()
            .is_none_or(|cache| cache.key != key)
        {
            self.bento_cache = Some(BentoCache {
                key,
                bands: Rc::new(bento_bands_expanded(key.0, columns, expanded)),
                columns,
                cell,
                gap,
                view_height: grid_view_height,
            });
        }
        let bands = self
            .bento_cache
            .as_ref()
            .map(|cache| cache.bands.clone())
            .unwrap_or_default();
        let list_key = (
            self.filtered.len(),
            columns,
            selected_pos,
            span_cols,
            span_rows,
            cell.to_bits(),
        );
        if self.grid_list_key != Some(list_key) {
            let target_scroll = self
                .transition
                .as_ref()
                .map(|transition| transition.to_scroll);
            let offset = match target_scroll {
                Some(scroll) => list_offset_for_scroll(&bands, cell, gap, scroll),
                None => self.grid_list.logical_scroll_top(),
            };
            self.grid_list
                .reset_with_uniform_height(bands.len(), px(2.0 * cell + 2.0 * gap));
            self.grid_list.scroll_to(offset);
            self.grid_list_key = Some(list_key);
        }
        let view = cx.entity();
        let items = self.items.clone();
        let filtered = self.filtered.clone();
        let cache = self.cache.clone();
        let thumbs = self.thumbs.clone();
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
        let details_icon = if self.settings.details_open {
            IconName::PanelRightClose
        } else {
            IconName::PanelRightOpen
        };
        let toolbar = div()
            .h(px(56.))
            .w_full()
            .px(px(GRID_PADDING))
            .flex()
            .items_center()
            .gap(px(10.))
            .border_b_1()
            .border_color(rgb(active().outline_variant))
            .child(Input::new(&self.search_input).w(px(230.)))
            .child(filter_tabs)
            .child(div().flex_1())
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(active().on_surface_variant))
                    .child(format!(
                        "{} of {} images",
                        self.filtered.len(),
                        self.total_found
                    )),
            )
            .child(
                icon_button("zoom-out", IconName::Minus, "Smaller tiles").on_click(cx.listener(
                    |this, _, _, cx| {
                        let prev = this.settings.tile_density.prev();
                        this.set_tile_density(prev, cx);
                    },
                )),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(active().on_surface_variant))
                    .child(density.label()),
            )
            .child(
                icon_button("zoom-in", IconName::Plus, "Larger tiles").on_click(cx.listener(
                    |this, _, _, cx| {
                        let next = this.settings.tile_density.next();
                        this.set_tile_density(next, cx);
                    },
                )),
            )
            .child(
                icon_button("toggle-details", details_icon, "Toggle details panel")
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_details(cx))),
            )
            .child(
                icon_button("choose-root", IconName::FolderOpen, "Choose folder")
                    .on_click(cx.listener(Self::open_picker)),
            )
            .child(
                icon_button("rescan-library", IconName::RefreshCw, "Rescan folder")
                    .on_click(cx.listener(Self::reload_library)),
            );
        let grid: AnyElement = if bands.is_empty() {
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
                                .text_color(rgb(active().on_surface))
                                .child("No images to show"),
                        )
                        .child(helper_text("Choose another folder or clear the search.")),
                )
                .into_any_element()
        } else {
            let content: AnyElement = if let Some(transition) = self.transition.as_ref() {
                self.render_transition_grid(transition, &items, &filtered, &cache, &thumbs, &view)
            } else {
                list(self.grid_list.clone(), move |band_index, _window, _cx| {
                    let band = &bands[band_index];
                    let mut children: Vec<AnyElement> = Vec::with_capacity(band.tiles.len());
                    for tile in &band.tiles {
                        let item_index = filtered[tile.item_index];
                        let item = &items[item_index];
                        let expanded = selected == Some(item_index);
                        let tile_width = tile.cols as f32 * cell + (tile.cols - 1) as f32 * gap;
                        let tile_height = tile.rows as f32 * cell + (tile.rows - 1) as f32 * gap;
                        let thumb =
                            thumbs.thumbnail(&item.path, grid_thumb_size(expanded, tile_width));
                        let x = GRID_PADDING + tile.col as f32 * (cell + gap);
                        let y = tile.row as f32 * (cell + gap);
                        children.push(
                            div()
                                .absolute()
                                .left(px(x))
                                .top(px(y))
                                .w(px(tile_width))
                                .h(px(tile_height))
                                .child(render_tile(
                                    item.clone(),
                                    item_index,
                                    cache.clone(),
                                    expanded,
                                    view.clone(),
                                    tile_width,
                                    tile_height,
                                    thumb,
                                    true,
                                    expanded,
                                ))
                                .into_any_element(),
                        );
                    }
                    div()
                        .relative()
                        .h(px(band.rows as f32 * (cell + gap)))
                        .w_full()
                        .children(children)
                        .into_any_element()
                })
                .h_full()
                .w_full()
                .into_any_element()
            };
            div()
                .flex_1()
                .min_h(px(0.))
                .min_w(px(0.))
                .child(content)
                .into_any_element()
        };
        let details: AnyElement = if self.settings.details_open {
            self.render_details_panel().into_any_element()
        } else {
            div().into_any_element()
        };
        div()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .flex()
            .flex_col()
            .child(toolbar)
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .flex()
                    .child(grid)
                    .child(details),
            )
            .into_any_element()
    }

    fn render_transition_grid(
        &self,
        transition: &GridTransition,
        items: &Rc<Vec<MediaItem>>,
        filtered: &Rc<Vec<usize>>,
        cache: &Entity<LruImageCache>,
        thumbs: &ThumbnailStore,
        view: &Entity<GalleryApp>,
    ) -> AnyElement {
        let raw = (transition.started.elapsed().as_secs_f32() / transition.duration.as_secs_f32())
            .clamp(0.0, 1.0);
        let eased = ease_out_cubic(raw);
        let scroll =
            transition.from_scroll + (transition.to_scroll - transition.from_scroll) * eased;
        let mut visible = HashSet::new();
        collect_visible_items(
            &transition.from_bands,
            transition.cell,
            transition.gap,
            transition.from_scroll,
            transition.view_height,
            &mut visible,
        );
        collect_visible_items(
            &transition.to_bands,
            transition.cell,
            transition.gap,
            transition.to_scroll,
            transition.view_height,
            &mut visible,
        );
        let mut indices: Vec<usize> = visible.into_iter().collect();
        indices.sort_by_key(|&index| {
            let selected = transition.from_selected == Some(filtered[index])
                || transition.to_selected == Some(filtered[index]);
            (selected, index)
        });
        let margin = transition.view_height * 0.75;
        let visible_at = |rect: TileRect, scroll: f32| {
            rect.y + rect.h >= scroll - margin && rect.y <= scroll + transition.view_height + margin
        };
        let mut children: Vec<AnyElement> = Vec::with_capacity(indices.len());
        for index in indices {
            let item_index = filtered[index];
            let Some(item) = items.get(item_index) else {
                continue;
            };
            let from = tile_rect(
                &transition.from_bands,
                transition.cell,
                transition.gap,
                index,
            )
            .filter(|rect| visible_at(*rect, transition.from_scroll));
            let to = tile_rect(&transition.to_bands, transition.cell, transition.gap, index)
                .filter(|rect| visible_at(*rect, transition.to_scroll));
            let (start, end) = match (from, to) {
                (Some(from), Some(to)) => (from, to),
                (None, Some(to)) => (to, to),
                (Some(from), None) => (from, from),
                (None, None) => continue,
            };
            let rect = lerp_rect(start, end, eased);
            let x = rect.x;
            let y = rect.y - scroll;
            let w = rect.w;
            let h = rect.h;
            let opacity = match (from.is_some(), to.is_some()) {
                (true, true) => 1.0,
                (false, true) => eased,
                (true, false) => 1.0 - eased,
                (false, false) => 0.0,
            };
            let selected = transition.to_selected == Some(item_index)
                || (transition.to_selected.is_none()
                    && transition.from_selected == Some(item_index));
            let large = selected || transition.from_selected == Some(item_index);
            let thumb = thumbs.thumbnail(&item.path, grid_thumb_size(large, start.w.max(end.w)));
            let tile = render_tile(
                item.clone(),
                item_index,
                cache.clone(),
                selected,
                view.clone(),
                w,
                h,
                thumb,
                false,
                large,
            );
            children.push(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .opacity(opacity)
                    .child(tile)
                    .into_any_element(),
            );
        }
        div()
            .id("grid-transition")
            .occlude()
            .relative()
            .w_full()
            .h_full()
            .overflow_hidden()
            .bg(rgb(active().surface))
            .children(children)
            .into_any_element()
    }

    fn render_details_panel(&self) -> impl IntoElement {
        let palette = active();
        let content = div()
            .w(px(264.))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(palette.surface_container_low))
            .border_l_1()
            .border_color(rgb(palette.outline_variant))
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(palette.on_surface))
                    .child("Details"),
            );
        let Some(path) = self.selected.and_then(|index| self.items.get(index)) else {
            return content.child(helper_text("Select a photo to see its details."));
        };
        let meta = std::fs::metadata(&path.path).ok();
        let mod_time = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| format_unix_time(d.as_secs()))
            .unwrap_or_else(|| "Unknown".into());
        let size = meta
            .as_ref()
            .map(|m| human_bytes(m.len() as i64))
            .unwrap_or_else(|| "Unknown".into());
        let dimensions = self
            .cached_image_dimensions(&path.path)
            .map(|(width, height)| {
                format!(
                    "{} x {} · {}",
                    width,
                    height,
                    aspect_orientation(width as f32 / height.max(1) as f32)
                )
            })
            .unwrap_or_else(|| "Unknown".into());
        let row = |label: &'static str, value: String| {
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(palette.on_surface_variant))
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(palette.on_surface))
                        .truncate()
                        .child(value),
                )
        };
        content
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(palette.on_surface))
                    .truncate()
                    .child(path.name.clone()),
            )
            .child(row("Path", path.path.display().to_string()))
            .child(row("Format", path.ext.to_ascii_uppercase()))
            .child(row("Dimensions", dimensions))
            .child(row("Size", size))
            .child(row("Modified", mod_time))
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
                                    .text_color(rgb(active().on_surface_variant))
                                    .child(id.clone()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .text_color(rgb(active().on_surface))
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
            .border_color(rgb(active().outline_variant))
            .children(PlanTab::ALL.into_iter().enumerate().map(|(index, tab)| {
                let selected_tab = self.model.plan_tab == tab;
                div()
                    .id(("plan-tab", index))
                    .h_full()
                    .px(px(14.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .border_b_2()
                    .when(selected_tab, |element| {
                        element.border_color(rgb(active().primary))
                    })
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if selected_tab {
                        rgb(active().primary)
                    } else {
                        rgb(active().on_surface_variant)
                    })
                    .hover(|style| style.text_color(rgb(active().on_surface)))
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
            .border_color(rgb(active().outline_variant))
            .text_size(px(11.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(active().on_surface_variant))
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
                        .border_color(rgb(active().outline_variant))
                        .text_size(px(12.))
                        .child(
                            div()
                                .w(px(140.))
                                .text_color(rgb(active().on_surface_variant))
                                .child(time.to_string()),
                        )
                        .child(
                            div()
                                .w(px(220.))
                                .text_color(rgb(active().on_surface))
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
                                .text_color(rgb(active().on_surface_variant))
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
                        .text_color(rgb(active().on_surface_variant))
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
                .border_color(rgb(active().outline_variant))
                .child(
                    div()
                        .w(px(120.))
                        .text_size(px(13.))
                        .text_color(rgb(active().on_surface_variant))
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_size(px(13.))
                        .text_color(rgb(active().on_surface))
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
                    .child(section_heading("Appearance"))
                    .child(helper_text(
                        "Choose the theme. System follows your desktop setting.",
                    ))
                    .child(
                        div().flex().items_center().gap(px(4.)).children(
                            [
                                ThemeSetting::System,
                                ThemeSetting::Light,
                                ThemeSetting::Dark,
                            ]
                            .into_iter()
                            .enumerate()
                            .map(|(index, theme)| {
                                let selected = self.settings.theme == theme;
                                action_button(
                                    ["theme-system", "theme-light", "theme-dark"][index],
                                    theme.label(),
                                    if selected {
                                        ButtonKind::Primary
                                    } else {
                                        ButtonKind::Secondary
                                    },
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.set_theme_setting(theme, window, cx)
                                    },
                                ))
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(section_heading("Library view"))
                    .child(helper_text("Set the tile size and the details panel."))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .children(TileDensity::ALL.into_iter().enumerate().map(
                                |(index, density)| {
                                    let selected = self.settings.tile_density == density;
                                    action_button(
                                        ["density-small", "density-medium", "density-large"][index],
                                        density.label(),
                                        if selected {
                                            ButtonKind::Primary
                                        } else {
                                            ButtonKind::Secondary
                                        },
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| this.set_tile_density(density, cx),
                                    ))
                                },
                            ))
                            .child(div().w(px(12.)))
                            .child(
                                action_button(
                                    "settings-details-toggle",
                                    if self.settings.details_open {
                                        "Details panel: on"
                                    } else {
                                        "Details panel: off"
                                    },
                                    if self.settings.details_open {
                                        ButtonKind::Primary
                                    } else {
                                        ButtonKind::Secondary
                                    },
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_details(cx))),
                            ),
                    ),
            )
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
                        .text_color(rgb(active().on_surface))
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
                        .text_color(rgb(active().on_surface))
                        .child(update.op.label()),
                )
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_size(px(12.))
                        .text_color(rgb(active().on_surface_variant))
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
                        .bg(rgb(active().surface_container_high))
                        .child(
                            div()
                                .h_full()
                                .w(relative(fraction))
                                .rounded(px(3.))
                                .bg(rgb(active().primary)),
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

fn format_unix_time(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02} UTC",
        y,
        m,
        d,
        rem / 3600,
        (rem % 3600) / 60
    )
}

#[allow(clippy::too_many_arguments)]
fn render_tile(
    item: MediaItem,
    index: usize,
    cache: Entity<LruImageCache>,
    selected: bool,
    view: Entity<GalleryApp>,
    width: f32,
    height: f32,
    thumb: Option<PathBuf>,
    clickable: bool,
    contain: bool,
) -> impl IntoElement {
    let name = SharedString::from(item.name);
    let fit = if contain {
        ObjectFit::Contain
    } else {
        ObjectFit::Cover
    };
    let image: AnyElement = match thumb {
        Some(path) => img(path)
            .image_cache(&cache)
            .size_full()
            .object_fit(fit)
            .into_any_element(),
        None => div()
            .size_full()
            .bg(rgb(active().surface_container_high))
            .into_any_element(),
    };
    let caption: Option<AnyElement> = if selected {
        Some(
            div()
                .absolute()
                .left(px(0.))
                .bottom(px(0.))
                .w_full()
                .px(px(10.))
                .py(px(6.))
                .bg(rgb(active().surface_container_highest))
                .text_size(px(12.))
                .text_color(rgb(active().on_surface))
                .truncate()
                .child(name.clone())
                .into_any_element(),
        )
    } else {
        None
    };
    div()
        .id(("tile", index))
        .relative()
        .w(px(width))
        .h(px(height))
        .bg(rgb(active().surface_container_lowest))
        .rounded(px(RADIUS))
        .border_1()
        .border_color(if selected {
            rgb(active().primary)
        } else {
            rgb(active().outline_variant)
        })
        .when(selected, |tile| tile.border_2())
        .shadow_sm()
        .overflow_hidden()
        .when(clickable, |tile| {
            tile.cursor_pointer().hover(|style| style.shadow_md())
        })
        .on_click(move |_, _, cx| {
            if clickable {
                view.update(cx, |this, cx| this.toggle_tile(index, cx));
            }
        })
        .child(image)
        .when_some(caption, |tile, caption| tile.child(caption))
}

impl Render for GalleryApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        set_active(self.palette);
        let mut root = div()
            .id("sift-root")
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .flex()
            .font_family(ui_font())
            .bg(rgb(active().surface))
            .text_color(rgb(active().on_surface))
            .on_action(cx.listener(Self::on_action_toggle_sidebar))
            .on_action(cx.listener(Self::on_action_toggle_theme))
            .on_action(cx.listener(Self::on_action_focus_search))
            .on_action(cx.listener(Self::on_action_open_settings))
            .on_action(cx.listener(Self::on_action_rescan))
            .on_action(cx.listener(Self::on_action_zoom_in))
            .on_action(cx.listener(Self::on_action_zoom_out))
            .on_action(cx.listener(Self::on_action_zoom_reset))
            .on_action(cx.listener(Self::on_action_toggle_details))
            .on_action(cx.listener(Self::on_action_close_overlay))
            .child(self.render_sidebar(cx));
        root = root.child(
            div()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .flex()
                .flex_col()
                .child(self.render_header(cx))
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
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            install_theme(cx);
            cx.bind_keys([
                KeyBinding::new("ctrl-b", ToggleSidebar, None),
                KeyBinding::new("ctrl-f", FocusSearch, None),
                KeyBinding::new("ctrl-i", ToggleDetails, None),
                KeyBinding::new("ctrl-r", RescanApp, None),
                KeyBinding::new("ctrl-minus", ZoomOut, None),
                KeyBinding::new("ctrl-equal", ZoomIn, None),
                KeyBinding::new("ctrl-0", ZoomReset, None),
                KeyBinding::new("ctrl-shift-s", OpenSettings, None),
                KeyBinding::new("escape", CloseOverlay, None),
            ]);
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
    #[test]
    fn transition_rect_interpolation_hits_endpoints() {
        use super::{TileRect, lerp_rect};
        let from = TileRect {
            x: 10.0,
            y: 20.0,
            w: 100.0,
            h: 100.0,
        };
        let to = TileRect {
            x: 40.0,
            y: 0.0,
            w: 500.0,
            h: 360.0,
        };
        assert_eq!(lerp_rect(from, to, 0.0), from);
        assert_eq!(lerp_rect(from, to, 1.0), to);
        let mid = lerp_rect(from, to, 0.5);
        assert_eq!(mid.x, 25.0);
        assert_eq!(mid.w, 300.0);
        assert_eq!(grid_thumb_size(false, 200.0), 256);
        assert_eq!(grid_thumb_size(true, 800.0), 1024);
        assert_eq!(grid_thumb_size(true, 1400.0), 1536);
    }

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
