#![cfg(target_os = "linux")]

use anyhow::Result;
use directories::{ProjectDirs, UserDirs};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{Icon, Theme};
use gpui_kit::prelude::*;
use gpui_kit::{
    Animation, AnimationExt, AnyElement, App, Bounds, ClickEvent, Context, Entity, FocusHandle,
    FontWeight, ImageCache, ImageCacheError, ImageCacheItem, IntoElement, KeyBinding,
    ListAlignment, ListOffset, ListState, MouseButton, ObjectFit, ParentElement, PathPromptOptions,
    Render, RenderImage, Resource, SharedString, Styled, Subscription, TitlebarOptions, Window,
    WindowAppearance, WindowBounds, WindowControlArea, WindowDecorations, WindowOptions, div, hash,
    img, list, px, relative, rgb, rgba, size,
};
use sift_core::error::ErrorCode;
use sift_core::progress::{CancelToken, Progress, ProgressEvent};
use sift_core::service::{CoreConfig, Engine, Overview};
use sift_core::timeline::Granularity;
#[cfg(feature = "semantic")]
use sift_gpui::model::AiSummary;
use sift_gpui::model::{
    AppModel, CleanSummary, ConfirmAction, DedupSummary, GranularityChoice, HistorySummary, OpKind,
    OverviewSummary, ProgressUpdate, ReviewCopyView, ReviewGroupView, ScanSummary, Screen,
    TaxonomyTag, TimelineSummary, UiError, UiPayload, UndoSummary,
};
use sift_gpui::settings::{ThemeSetting, UiSettings};
use sift_gpui::thumbs::ThumbnailStore;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

use sift_gpui::design::{
    DEFAULT_SEED, GRID_GAP, GRID_PADDING, MIN_TILE_WIDTH, Palette, RADIUS, TITLEBAR_HEIGHT, active,
    set_active,
};
use sift_gpui::library::{
    BentoBand, DEFAULT_LIMIT, ExpandedTile, Library, MediaItem, aspect_orientation,
    bento_bands_expanded, expanded_span_for_aspect, grid_columns_for, probe_image_dimensions,
    scan_media,
};

gpui_kit::actions!(sift_desktop, [OpenSettings, CloseOverlay]);

const IMAGE_CACHE_ITEMS: usize = 48;
const DEDUP_KINDS: [&str; 5] = ["exact", "creation", "resized", "similar", "video"];

enum WorkerCmd {
    Open,
    SetOut(PathBuf),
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
        kinds: Vec<String>,
        cancel: CancelToken,
    },
    Clean {
        apply: bool,
        cancel: CancelToken,
    },
    SaveReview {
        groups: Vec<ReviewGroupView>,
    },
    UndoOperation {
        op_id: String,
        cancel: CancelToken,
    },
    Audit,
    Doctor,
    ModelsFetch {
        cancel: CancelToken,
    },
    TagPhotos {
        cancel: CancelToken,
    },
    Organize {
        cancel: CancelToken,
    },
    LoadTaxonomy,
    AddTag {
        name: String,
        prompts: Vec<String>,
    },
    RemoveTag {
        name: String,
    },
}

enum WorkerMsg {
    Opened {
        recovery: Option<String>,
    },
    OpenFailed(UiError),
    Error(UiError),
    Progress(ProgressUpdate),
    Finished {
        op: OpKind,
        result: Result<UiPayload, UiError>,
    },
    Sync {
        overview: OverviewSummary,
        operations: Vec<HistorySummary>,
    },
    ReviewGroups(Vec<ReviewGroupView>),
    Taxonomy(Vec<TaxonomyTag>),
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
        "Recovered {} · failed {} · cleaned {}",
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

fn to_operation(op: sift_core::catalog::OperationSummary) -> HistorySummary {
    HistorySummary {
        op_id: op.op_id,
        ts: op.ts,
        op: op.op,
        kind: op.kind,
        status: op.status,
        entries: op.entries,
        failed: op.failed,
        restored: op.restored,
        reversible: op.reversible,
    }
}

fn to_review_groups(groups: Vec<sift_core::review::ReviewGroup>) -> Vec<ReviewGroupView> {
    groups
        .into_iter()
        .map(|group| ReviewGroupView {
            id: group.id,
            kind: group.kind,
            keeper: group.keeper.path,
            keeper_size: group.keeper.size,
            copies: group
                .copies
                .into_iter()
                .map(|copy| ReviewCopyView {
                    path: copy.path,
                    size: copy.size,
                })
                .collect(),
            remove: group.remove,
        })
        .collect()
}

fn to_decision_groups(groups: Vec<ReviewGroupView>) -> Vec<sift_core::review::DecisionGroup> {
    groups
        .into_iter()
        .map(|group| sift_core::review::DecisionGroup {
            id: group.id,
            kind: group.kind,
            keeper: group.keeper,
            copies: group.copies.into_iter().map(|copy| copy.path).collect(),
            decision: String::new(),
            remove: group.remove,
        })
        .collect()
}

fn to_taxonomy(spec: sift_core::taxonomy::TaxonomySpec) -> Vec<TaxonomyTag> {
    spec.categories
        .into_iter()
        .map(|category| TaxonomyTag {
            name: category.name,
            prompts: category.prompts,
        })
        .collect()
}

fn send_sync(engine: &Engine, tx: &Sender<WorkerMsg>) {
    if let (Ok(overview), Ok(operations)) = (engine.overview(), engine.operations()) {
        let _ = tx.send(WorkerMsg::Sync {
            overview: to_overview(overview),
            operations: operations.into_iter().map(to_operation).collect(),
        });
    }
}

fn send_review_groups(engine: &Engine, tx: &Sender<WorkerMsg>) {
    if let Ok(groups) = engine.review_groups() {
        let _ = tx.send(WorkerMsg::ReviewGroups(to_review_groups(groups)));
    }
}

fn send_taxonomy(engine: &Engine, tx: &Sender<WorkerMsg>) {
    if let Ok(spec) = engine.taxonomy_spec(&taxonomy_path(engine)) {
        let _ = tx.send(WorkerMsg::Taxonomy(to_taxonomy(spec)));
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

fn taxonomy_path(engine: &Engine) -> PathBuf {
    engine.config().data_dir.join("taxonomy.toml")
}

#[cfg(feature = "semantic")]
fn ensure_taxonomy(engine: &mut Engine) -> Result<PathBuf> {
    let path = taxonomy_path(engine);
    if !path.is_file() {
        engine.taxonomy_init(&path, false)?;
    }
    Ok(path)
}

fn handle_cmd(engine: &mut Engine, tx: &Sender<WorkerMsg>, cmd: WorkerCmd) {
    match cmd {
        WorkerCmd::Open => send_sync(engine, tx),
        WorkerCmd::SetOut(out) => {
            engine.set_out_dir(out);
            send_sync(engine, tx);
        }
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
        WorkerCmd::PlanDedup { kinds, cancel } => {
            let review_tx = tx.clone();
            run_op(
                engine,
                tx,
                OpKind::PlanDedup,
                cancel,
                move |engine, progress| {
                    let plan = engine.plan_dedup(&kinds, progress)?;
                    if let Ok(groups) = engine.review_groups() {
                        let _ = review_tx.send(WorkerMsg::ReviewGroups(to_review_groups(groups)));
                    }
                    Ok(UiPayload::DedupPlanned(DedupSummary {
                        groups: plan.groups.len(),
                        copies: plan.copies,
                        bytes_reclaimable: plan.bytes_reclaimable,
                        review_groups: plan.groups.iter().filter(|g| g.review_only).count(),
                        errors: plan.errors.len(),
                    }))
                },
            )
        }
        WorkerCmd::Clean { apply, cancel } => {
            run_op(engine, tx, OpKind::Clean, cancel, |engine, progress| {
                let report = engine.clean(None, apply, progress)?;
                Ok(UiPayload::Cleaned(CleanSummary {
                    applied: report.applied,
                    groups: report.groups,
                    planned: report.planned,
                    moved: report.moved,
                    skipped: report.skipped,
                    bytes_moved: report.bytes_moved,
                    errors: report.errors.len(),
                }))
            })
        }
        WorkerCmd::SaveReview { groups } => {
            if let Err(err) = engine.save_review_decisions(&to_decision_groups(groups)) {
                let _ = tx.send(WorkerMsg::Error(to_ui_error(&format!("{err:#}"))));
            }
        }
        WorkerCmd::UndoOperation { op_id, cancel } => {
            run_op(engine, tx, OpKind::Undo, cancel, move |engine, progress| {
                let report = engine.undo_operation(&op_id, progress)?;
                Ok(UiPayload::Undone(UndoSummary {
                    removed: report.removed,
                    restored: report.restored,
                    skipped: report.skipped,
                    errors: report.errors.len(),
                    elapsed_ms: report.elapsed_ms,
                }))
            })
        }
        WorkerCmd::Audit => {
            let cancel = CancelToken::new();
            run_op(engine, tx, OpKind::Audit, cancel, |engine, _| {
                let report = engine.audit(sift_core::audit::AuditFormat::Html, None)?;
                Ok(UiPayload::Notice(format!("Audit · {}", report.path)))
            })
        }
        WorkerCmd::Doctor => {
            let cancel = CancelToken::new();
            run_op(engine, tx, OpKind::Doctor, cancel, |engine, _| {
                let report = engine.doctor(None)?;
                Ok(UiPayload::Notice(format!("Doctor · {}", report.bundle)))
            })
        }
        WorkerCmd::ModelsFetch { cancel } => run_op(
            engine,
            tx,
            OpKind::ModelsFetch,
            cancel,
            |engine, progress| {
                #[cfg(feature = "semantic")]
                {
                    let report = engine.models_fetch(None, progress)?;
                    Ok(UiPayload::Ai(AiSummary {
                        step: "Model".into(),
                        lines: vec![
                            ("Downloaded".into(), report.fetched.to_string()),
                            ("Existing".into(), report.existing.to_string()),
                            ("Size".into(), human_bytes(report.bytes as i64)),
                        ],
                    }))
                }
                #[cfg(not(feature = "semantic"))]
                {
                    let _ = (engine, progress);
                    anyhow::bail!("semantic feature not built")
                }
            },
        ),
        WorkerCmd::TagPhotos { cancel } => {
            run_op(engine, tx, OpKind::Classify, cancel, |engine, progress| {
                #[cfg(feature = "semantic")]
                {
                    let tax = ensure_taxonomy(engine)?;
                    let embedded = engine.embed(None, None, 4, progress)?;
                    let report = engine.classify(tax, None, progress)?;
                    let mut lines = vec![
                        ("Indexed".into(), embedded.embedded.to_string()),
                        ("Tagged".into(), report.classified.to_string()),
                        ("Unknown".into(), report.unknown.to_string()),
                    ];
                    for (category, count) in report.counts.iter().take(8) {
                        lines.push((category.clone(), count.to_string()));
                    }
                    Ok(UiPayload::Ai(AiSummary {
                        step: "Tags".into(),
                        lines,
                    }))
                }
                #[cfg(not(feature = "semantic"))]
                {
                    let _ = (engine, progress);
                    anyhow::bail!("semantic feature not built")
                }
            })
        }
        WorkerCmd::Organize { cancel } => run_op(
            engine,
            tx,
            OpKind::OrganizeApply,
            cancel,
            |engine, progress| {
                #[cfg(feature = "semantic")]
                {
                    let tax = ensure_taxonomy(engine)?;
                    let report = engine.organize(tax, None, true, progress)?;
                    Ok(UiPayload::Ai(AiSummary {
                        step: "Copied".into(),
                        lines: vec![
                            ("Planned".into(), report.planned_files.to_string()),
                            ("Copied".into(), report.placed.to_string()),
                            ("Skipped".into(), report.skipped.to_string()),
                        ],
                    }))
                }
                #[cfg(not(feature = "semantic"))]
                {
                    let _ = (engine, progress);
                    anyhow::bail!("semantic feature not built")
                }
            },
        ),
        WorkerCmd::LoadTaxonomy => send_taxonomy(engine, tx),
        WorkerCmd::AddTag { name, prompts } => {
            let path = taxonomy_path(engine);
            let result = engine.taxonomy_spec(&path).and_then(|mut spec| {
                let name = name.trim();
                if name.is_empty() {
                    anyhow::bail!("tag needs a name");
                }
                if spec
                    .categories
                    .iter()
                    .any(|category| category.name.eq_ignore_ascii_case(name))
                {
                    anyhow::bail!("tag already exists");
                }
                if prompts.is_empty() {
                    anyhow::bail!("tag needs prompts");
                }
                spec.categories.push(sift_core::taxonomy::CategorySpec {
                    name: name.into(),
                    prompts,
                    ..Default::default()
                });
                engine.taxonomy_save(&path, &spec)
            });
            match result {
                Ok(_) => send_taxonomy(engine, tx),
                Err(err) => {
                    let _ = tx.send(WorkerMsg::Error(to_ui_error(&format!("{err:#}"))));
                }
            }
        }
        WorkerCmd::RemoveTag { name } => {
            let path = taxonomy_path(engine);
            let result = engine.taxonomy_spec(&path).and_then(|mut spec| {
                spec.categories.retain(|category| category.name != name);
                if spec.categories.is_empty() {
                    anyhow::bail!("keep at least one tag");
                }
                engine.taxonomy_save(&path, &spec)
            });
            match result {
                Ok(_) => send_taxonomy(engine, tx),
                Err(err) => {
                    let _ = tx.send(WorkerMsg::Error(to_ui_error(&format!("{err:#}"))));
                }
            }
        }
    }
}

fn spawn_worker(config: CoreConfig, tx: Sender<WorkerMsg>) -> Sender<WorkerCmd> {
    let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCmd>();
    std::thread::spawn(move || {
        let mut config = config;
        let mut engine: Option<Engine> = None;
        while let Ok(cmd) = cmd_rx.recv() {
            match cmd {
                WorkerCmd::Open => match Engine::open(config.clone()) {
                    Ok(opened) => {
                        let _ = tx.send(WorkerMsg::Opened {
                            recovery: recovery_note(opened.recovery()),
                        });
                        send_sync(&opened, &tx);
                        send_taxonomy(&opened, &tx);
                        send_review_groups(&opened, &tx);
                        engine = Some(opened);
                    }
                    Err(err) => {
                        let _ = tx.send(WorkerMsg::OpenFailed(to_ui_error(&format!("{err:#}"))));
                    }
                },
                WorkerCmd::SetOut(out) => {
                    config.out_dir = out.clone();
                    if let Some(open) = engine.as_mut() {
                        open.set_out_dir(out);
                        send_sync(open, &tx);
                    }
                }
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
    apply_component_theme(Palette::from_seed(DEFAULT_SEED, false), cx);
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
}

fn action_button(
    id: &'static str,
    label: impl Into<SharedString>,
    kind: ButtonKind,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .h(px(48.))
        .px(px(18.))
        .rounded(px(RADIUS))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(15.))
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
                .bg(rgb(active().surface_container_low))
                .text_color(rgb(active().on_surface))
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
        .child(label.into())
}

fn icon_button(
    id: &'static str,
    icon: IconName,
    label: &'static str,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .size(px(44.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_color(rgb(active().on_surface_variant))
        .hover(|style| style.bg(rgb(active().surface_container_high)))
        .aria_label(label)
        .child(Icon::new(icon).size(px(20.)))
}

fn section_card() -> gpui_kit::Div {
    div()
        .w_full()
        .bg(rgb(active().surface_container_low))
        .rounded(px(RADIUS))
        .p(px(24.))
}

fn metric(label: &'static str, value: String) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .min_w(px(120.))
        .child(
            div()
                .text_size(px(14.))
                .text_color(rgb(active().on_surface_variant))
                .child(label),
        )
        .child(
            div()
                .text_size(px(28.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(active().on_surface))
                .child(value),
        )
}

fn helper_text(text: impl Into<SharedString>) -> impl IntoElement {
    div()
        .text_size(px(15.))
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

fn operation_label(op: &str) -> String {
    if op.starts_with("move:dates:") {
        "Sorted dates".into()
    } else if op.starts_with("move:staging:") {
        "Kept copies".into()
    } else if op.starts_with("clean:") {
        "Removed duplicates".into()
    } else if op.starts_with("organize:") {
        "Copied tagged".into()
    } else if op.starts_with("cluster:") {
        "Copied groups".into()
    } else if op.starts_with("quarantine:") {
        "Moved duplicates".into()
    } else if op == "undo" || op.starts_with("undo:") {
        "Undo".into()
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
    filtered: Rc<Vec<usize>>,
    selected: Option<usize>,
    cache: Entity<LruImageCache>,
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
    menu_open: bool,
    settings_open: bool,
    about_open: bool,
    dedup_kinds: HashSet<String>,
    tag_name_input: Entity<InputState>,
    tag_prompt_input: Entity<InputState>,
    undo_op_id: Option<String>,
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
        let palette = Palette::from_seed(settings.seed_color, is_dark);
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
        let tag_name_input = cx.new(|cx| InputState::new(window, cx).placeholder("Tag name"));
        let tag_prompt_input = cx.new(|cx| InputState::new(window, cx).placeholder("Prompt words"));
        let filtered = Rc::new((0..library.items.len()).collect::<Vec<_>>());
        let dedup_kinds = DEDUP_KINDS.iter().map(|kind| kind.to_string()).collect();
        let cache = cx.new(|cx| LruImageCache::new(IMAGE_CACHE_ITEMS, cx));
        let app = Self {
            model,
            cmd_tx,
            active_cancel: None,
            items: Rc::new(library.items),
            total_found: library.total_found,
            filtered,
            selected: None,
            cache,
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
            menu_open: false,
            settings_open: false,
            about_open: false,
            dedup_kinds,
            tag_name_input,
            tag_prompt_input,
            undo_op_id: None,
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
        self.palette = Palette::from_seed(self.settings.seed_color, self.is_dark);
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
        let has_root = !self.model.root.as_os_str().is_empty();
        if screen == Screen::Dedup && has_root && self.model.dedup.is_none() {
            self.plan_dedup_auto(cx);
        } else if screen == Screen::Sort && has_root && self.model.dates.is_none() {
            self.plan_dates_auto(cx);
        } else if screen == Screen::Ai {
            let _ = self.cmd_tx.send(WorkerCmd::LoadTaxonomy);
        }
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

    fn set_seed_color(&mut self, seed: u32, window: &Window, cx: &mut Context<Self>) {
        self.settings.seed_color = seed & 0xff_ffff;
        self.refresh_palette(window, cx);
        self.persist_settings();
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

    fn on_action_open_settings(
        &mut self,
        _: &OpenSettings,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings_open = true;
        self.menu_open = false;
        cx.notify();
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
        } else if self.settings_open {
            self.settings_open = false;
        } else if self.menu_open {
            self.menu_open = false;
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
            WorkerMsg::Error(err) => self.model.error = Some(err),
            WorkerMsg::Progress(update) => self.model.on_progress(update),
            WorkerMsg::Finished { op, result } => {
                let ok = result.is_ok();
                self.active_cancel = None;
                self.model.finish_op(op, result);
                if ok && op == OpKind::Clean {
                    self.model.dedup = None;
                    self.model.review_groups.clear();
                    self.model.review_index = 0;
                }
            }
            WorkerMsg::Sync {
                overview,
                operations,
            } => self.model.apply_sync(overview, operations),
            WorkerMsg::ReviewGroups(groups) => self.model.set_review_groups(groups),
            WorkerMsg::Taxonomy(tags) => self.model.set_taxonomy(tags),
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

    fn plan_dates_auto(&mut self, cx: &mut Context<Self>) {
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

    fn plan_dedup_auto(&mut self, cx: &mut Context<Self>) {
        let kinds: Vec<String> = DEDUP_KINDS
            .iter()
            .filter(|kind| self.dedup_kinds.contains(**kind))
            .map(|kind| (*kind).to_string())
            .collect();
        if kinds.is_empty() {
            self.model.error = Some(UiError::new("invalid_input", "Choose one match"));
            cx.notify();
            return;
        }
        self.start_op(
            OpKind::PlanDedup,
            move |cancel| WorkerCmd::PlanDedup {
                kinds: kinds.clone(),
                cancel,
            },
            cx,
        );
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
            ConfirmAction::ApplyDedup => {}
            ConfirmAction::CleanDedup => self.start_op(
                OpKind::Clean,
                move |cancel| WorkerCmd::Clean {
                    apply: true,
                    cancel,
                },
                cx,
            ),
            ConfirmAction::Organize => self.start_op(
                OpKind::OrganizeApply,
                move |cancel| WorkerCmd::Organize { cancel },
                cx,
            ),
            ConfirmAction::Undo => {
                let op_id = self.undo_op_id.take().unwrap_or_default();
                self.start_op(
                    OpKind::Undo,
                    move |cancel| WorkerCmd::UndoOperation { op_id, cancel },
                    cx,
                )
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

    fn set_granularity(&mut self, granularity: GranularityChoice, cx: &mut Context<Self>) {
        self.model.set_granularity(granularity);
        self.model.dates = None;
        self.plan_dates_auto(cx);
        cx.notify();
    }

    fn apply_library(&mut self, library: Library, cx: &mut Context<Self>) {
        self.total_found = library.total_found;
        self.items = Rc::new(library.items);
        self.filtered = Rc::new((0..self.items.len()).collect());
        self.selected = None;
        self.image_dims.clear();
        self.bento_cache = None;
        self.transition = None;
        self.model.dedup = None;
        self.model.dates = None;
        self.model.review_groups.clear();
        self.model.review_index = 0;
        cx.notify();
    }

    fn choose_library_dir(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose pictures folder".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = receiver.await
                && let Some(root) = paths.pop()
                && let Ok(library) = scan_media(&root, DEFAULT_LIMIT)
            {
                let _ = this.update(cx, |app, cx| {
                    app.model.set_root(root.clone());
                    app.settings.library_root = Some(root.clone());
                    app.apply_library(library, cx);
                    app.persist_settings();
                    if app.model.ready {
                        app.start_op(
                            OpKind::Scan,
                            move |cancel| WorkerCmd::Scan {
                                root: root.clone(),
                                cancel,
                            },
                            cx,
                        );
                    }
                    if app.settings.out_dir.is_none() {
                        app.choose_output_dir(cx);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn open_picker(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.choose_library_dir(cx);
    }

    fn choose_output_dir(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose output folder".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = receiver.await
                && let Some(out) = paths.pop()
            {
                let _ = this.update(cx, |app, cx| {
                    app.model.out_dir = out.clone();
                    app.settings.out_dir = Some(out.clone());
                    app.persist_settings();
                    let _ = app.cmd_tx.send(WorkerCmd::SetOut(out));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn choose_output_click(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.choose_output_dir(cx);
    }

    fn toggle_dedup_kind(&mut self, kind: &'static str, cx: &mut Context<Self>) {
        if !self.dedup_kinds.remove(kind) {
            self.dedup_kinds.insert(kind.to_string());
        }
        if !self.model.root.as_os_str().is_empty() {
            self.model.dedup = None;
            self.model.review_groups.clear();
            self.model.review_index = 0;
            self.plan_dedup_auto(cx);
        }
        cx.notify();
    }

    fn open_menu(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.menu_open = !self.menu_open;
        self.settings_open = false;
        cx.notify();
    }

    fn close_overlays(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.menu_open = false;
        self.settings_open = false;
        self.about_open = false;
        cx.notify();
    }

    fn open_settings_sheet(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.menu_open = false;
        self.settings_open = true;
        cx.notify();
    }

    fn run_audit(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.menu_open = false;
        self.start_op(OpKind::Audit, |_| WorkerCmd::Audit, cx);
    }

    fn run_doctor(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.menu_open = false;
        self.start_op(OpKind::Doctor, |_| WorkerCmd::Doctor, cx);
    }

    fn open_about(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.about_open = true;
        self.menu_open = false;
        cx.notify();
    }

    fn request_undo(&mut self, op_id: String, cx: &mut Context<Self>) {
        self.undo_op_id = Some(op_id);
        self.model.request_confirm(ConfirmAction::Undo);
        cx.notify();
    }

    fn review_total(&self) -> usize {
        self.model
            .review_groups
            .iter()
            .map(|group| group.copies.len())
            .sum()
    }

    fn slide_target(&self, slide: usize) -> Option<(usize, usize)> {
        let mut seen = 0usize;
        for (gi, group) in self.model.review_groups.iter().enumerate() {
            if slide < seen + group.copies.len() {
                return Some((gi, slide - seen));
            }
            seen += group.copies.len();
        }
        None
    }

    fn set_review_index(&mut self, delta: isize, cx: &mut Context<Self>) {
        let total = self.review_total();
        if total == 0 {
            return;
        }
        let next = (self.model.review_index as isize + delta).clamp(0, total as isize - 1);
        self.model.review_index = next as usize;
        cx.notify();
    }

    fn decide_review(&mut self, remove: bool, cx: &mut Context<Self>) {
        let Some((gi, ci)) = self.slide_target(self.model.review_index) else {
            return;
        };
        let copy_path = self.model.review_groups[gi].copies[ci].path.clone();
        let group = &mut self.model.review_groups[gi];
        if remove {
            if !group.remove.contains(&copy_path) {
                group.remove.push(copy_path);
            }
        } else {
            group.remove.retain(|path| path != &copy_path);
        }
        let groups = self.model.review_groups.clone();
        let _ = self.cmd_tx.send(WorkerCmd::SaveReview { groups });
        let total = self.review_total();
        if self.model.review_index + 1 < total {
            self.model.review_index += 1;
        }
        cx.notify();
    }

    fn remove_selected_count(&self) -> usize {
        self.model
            .review_groups
            .iter()
            .map(|group| group.remove.len())
            .sum()
    }

    fn ask_remove_duplicates(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.remove_selected_count() == 0 {
            self.model.error = Some(UiError::new("invalid_input", "Choose copies"));
            cx.notify();
            return;
        }
        self.model.request_confirm(ConfirmAction::CleanDedup);
        cx.notify();
    }

    fn add_tag(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let name = self.tag_name_input.read(cx).value().trim().to_string();
        let raw = self.tag_prompt_input.read(cx).value().to_string();
        let prompts: Vec<String> = raw
            .split([',', '\n'])
            .map(|part| part.trim().to_string())
            .filter(|part| !part.is_empty())
            .collect();
        if name.is_empty() || prompts.is_empty() {
            self.model.error = Some(UiError::new("invalid_input", "Add name and prompt"));
            cx.notify();
            return;
        }
        let _ = self.cmd_tx.send(WorkerCmd::AddTag { name, prompts });
        cx.notify();
    }

    fn remove_tag(&mut self, name: String, cx: &mut Context<Self>) {
        let _ = self.cmd_tx.send(WorkerCmd::RemoveTag { name });
        cx.notify();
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
                            .child(div().text_size(px(15.)).child(err.message.clone()))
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
                    .text_size(px(15.))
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
        let content_width = window.viewport_size().width.as_f32().max(320.0);
        let columns = grid_columns_for(content_width, MIN_TILE_WIDTH);
        let usable =
            (content_width - 2.0 * GRID_PADDING - GRID_GAP * (columns - 1) as f32).max(64.0);
        let cell = (usable / columns as f32).max(48.0);
        let gap = GRID_GAP;
        let grid_view_height =
            (window.viewport_size().height.as_f32() - TITLEBAR_HEIGHT - GRID_TOOLBAR_HEIGHT)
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
        let photos = self
            .items
            .iter()
            .filter(|item| !sift_gpui::library::is_video_ext(&item.ext))
            .count();
        let videos = self.items.len().saturating_sub(photos);
        let toolbar = div()
            .h(px(GRID_TOOLBAR_HEIGHT))
            .w_full()
            .px(px(GRID_PADDING))
            .flex()
            .items_center()
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(active().on_surface_variant))
                    .child(format!("{photos} photos · {videos} videos")),
            );
        let root_chosen = !self.model.root.as_os_str().is_empty();
        let grid: AnyElement = if bands.is_empty() {
            let label = if root_chosen {
                "No media"
            } else {
                "Choose pictures folder"
            };
            div()
                .flex_1()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .p(px(24.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(20.))
                        .items_center()
                        .child(
                            div()
                                .text_size(px(26.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(active().on_surface))
                                .child(label),
                        )
                        .child(
                            action_button("empty-choose", "Choose folder", ButtonKind::Primary)
                                .on_click(cx.listener(Self::open_picker)),
                        ),
                )
                .into_any_element()
        } else {
            let bands_for_list = bands.clone();
            let content: AnyElement = if let Some(transition) = self.transition.as_ref() {
                self.render_transition_grid(transition, &items, &filtered, &cache, &thumbs, &view)
            } else {
                list(self.grid_list.clone(), move |band_index, _window, _cx| {
                    let band = &bands_for_list[band_index];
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
        let has_bands = !bands.is_empty();
        let details: AnyElement = if self.selected.is_some() && has_bands {
            div()
                .absolute()
                .left(px(GRID_PADDING))
                .bottom(px(GRID_PADDING))
                .child(self.render_details_panel())
                .into_any_element()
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
                    .relative()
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
        let Some(path) = self.selected.and_then(|index| self.items.get(index)) else {
            return div();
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
                        .text_size(px(13.))
                        .text_color(rgb(palette.on_surface_variant))
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(15.))
                        .text_color(rgb(palette.on_surface))
                        .truncate()
                        .child(value),
                )
        };
        div()
            .w(px(340.))
            .bg(rgb(palette.surface_container_high))
            .rounded(px(RADIUS))
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(17.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(palette.on_surface))
                    .truncate()
                    .child(path.name.clone()),
            )
            .child(row("Format", path.ext.to_ascii_uppercase()))
            .child(row("Dimensions", dimensions))
            .child(row("Size", size))
            .child(row("Modified", mod_time))
    }

    fn render_titlebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = Screen::available()
            .iter()
            .copied()
            .enumerate()
            .map(|(index, screen)| {
                let selected = self.model.screen == screen;
                div()
                    .id(("tab", index))
                    .h(px(44.))
                    .px(px(20.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .text_size(px(15.))
                    .font_weight(if selected {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .bg(if selected {
                        rgb(active().primary_container)
                    } else {
                        rgb(active().surface_container_low)
                    })
                    .text_color(if selected {
                        rgb(active().on_primary_container)
                    } else {
                        rgb(active().on_surface_variant)
                    })
                    .hover(|style| style.bg(rgb(active().surface_container_high)))
                    .aria_selected(selected)
                    .on_click(cx.listener(move |this, _, _, cx| this.navigate(screen, cx)))
                    .child(screen.label())
            });
        let controls = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(
                icon_button("menu", IconName::Menu, "Menu").on_click(cx.listener(Self::open_menu)),
            )
            .child(window_button(
                "window-min",
                IconName::WindowMinimize,
                "Minimize",
                WindowButtonAction::Minimize,
            ))
            .child(window_button(
                "window-max",
                IconName::WindowMaximize,
                "Maximize",
                WindowButtonAction::Maximize,
            ))
            .child(window_button(
                "window-close",
                IconName::WindowClose,
                "Close",
                WindowButtonAction::Close,
            ));
        div()
            .id("titlebar")
            .h(px(TITLEBAR_HEIGHT))
            .w_full()
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(10.))
            .window_control_area(WindowControlArea::Drag)
            .child(div().w(px(176.)))
            .child(
                div().flex_1().flex().justify_center().child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .p(px(4.))
                        .rounded_full()
                        .bg(rgb(active().surface_container_low))
                        .children(tabs),
                ),
            )
            .child(controls)
    }

    fn render_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        modal_overlay(
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(section_heading("Menu"))
                .child(
                    action_button("menu-settings", "Settings", ButtonKind::Ghost)
                        .w_full()
                        .on_click(cx.listener(Self::open_settings_sheet)),
                )
                .child(
                    action_button("menu-audit", "Audit", ButtonKind::Ghost)
                        .w_full()
                        .on_click(cx.listener(Self::run_audit)),
                )
                .child(
                    action_button("menu-doctor", "Doctor", ButtonKind::Ghost)
                        .w_full()
                        .on_click(cx.listener(Self::run_doctor)),
                )
                .child(
                    action_button("menu-close", "Close", ButtonKind::Secondary)
                        .w_full()
                        .on_click(cx.listener(Self::close_overlays)),
                )
                .child(
                    action_button("menu-about", "About sift", ButtonKind::Ghost)
                        .w_full()
                        .on_click(cx.listener(Self::open_about)),
                ),
        )
        .into_any_element()
    }

    fn render_about(&self, cx: &mut Context<Self>) -> AnyElement {
        modal_overlay(
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(section_heading("About sift"))
                .child(helper_text(format!(
                    "Version {}",
                    env!("CARGO_PKG_VERSION")
                )))
                .child(helper_text("Local photo organizer"))
                .child(
                    div().flex().justify_end().child(
                        action_button("about-close", "Close", ButtonKind::Secondary)
                            .on_click(cx.listener(Self::close_overlays)),
                    ),
                ),
        )
        .into_any_element()
    }

    fn render_sort(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let granularity = self.model.granularity;
        let mut content = div()
            .id("sort-scroll")
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_y_scroll()
            .px(px(GRID_PADDING))
            .py(px(24.))
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .children(GranularityChoice::ALL.into_iter().map(|choice| {
                        action_button(
                            match choice {
                                GranularityChoice::Year => "sort-year",
                                GranularityChoice::Month => "sort-month",
                                GranularityChoice::Week => "sort-week",
                            },
                            choice.label(),
                            if granularity == choice {
                                ButtonKind::Primary
                            } else {
                                ButtonKind::Secondary
                            },
                        )
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.set_granularity(choice, cx)),
                        )
                    }))
                    .child(div().flex_1())
                    .when(self.model.dates.is_some(), |row| {
                        row.child(
                            action_button("apply-dates", "Sort files", ButtonKind::Primary)
                                .on_click(cx.listener(|this, event, window, cx| {
                                    this.ask_confirm(ConfirmAction::ApplyDates, event, window, cx)
                                })),
                        )
                    }),
            );
        if let Some(dates) = &self.model.dates {
            content = content.child(
                section_card()
                    .flex()
                    .items_center()
                    .gap(px(40.))
                    .flex_wrap()
                    .child(metric("Dated", dates.dated.to_string()))
                    .child(metric("Undated", dates.undated.to_string()))
                    .child(metric("Folders", dates.groups.to_string()))
                    .child(metric("Errors", dates.errors.to_string())),
            );
        } else {
            content = content.child(helper_text("Previewing dates"));
        }
        content.into_any_element()
    }

    fn review_preview(&self, path: &str, label: &str, highlight_error: bool) -> impl IntoElement {
        let thumb = self.thumbs.thumbnail(Path::new(path), 1024);
        let name = Path::new(path)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string());
        let image: AnyElement = match thumb {
            Some(thumb) => img(thumb)
                .image_cache(&self.cache)
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => div()
                .size_full()
                .bg(rgb(active().surface_container_high))
                .into_any_element(),
        };
        div()
            .flex_1()
            .min_w(px(240.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .px(px(14.))
                            .py(px(6.))
                            .rounded_full()
                            .bg(if highlight_error {
                                rgb(active().error_container)
                            } else {
                                rgb(active().primary_container)
                            })
                            .text_color(if highlight_error {
                                rgb(active().on_error_container)
                            } else {
                                rgb(active().on_primary_container)
                            })
                            .text_size(px(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(label.to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(rgb(active().on_surface_variant))
                            .child(name),
                    ),
            )
            .child(
                div()
                    .h(px(360.))
                    .w_full()
                    .rounded(px(RADIUS))
                    .overflow_hidden()
                    .bg(rgb(active().surface_container_low))
                    .child(image),
            )
    }

    fn render_dedup(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let kinds = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .flex_wrap()
            .children(DEDUP_KINDS.into_iter().enumerate().map(|(index, kind)| {
                let label = match kind {
                    "exact" => "Same file",
                    "creation" => "Edited",
                    "resized" => "Resized",
                    "similar" => "Similar",
                    _ => "Video",
                };
                let on = self.dedup_kinds.contains(kind);
                action_button(
                    [
                        "kind-exact",
                        "kind-creation",
                        "kind-resized",
                        "kind-similar",
                        "kind-video",
                    ][index],
                    label,
                    if on {
                        ButtonKind::Primary
                    } else {
                        ButtonKind::Secondary
                    },
                )
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_dedup_kind(kind, cx)))
            }));
        let mut content = div()
            .id("dedup-scroll")
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_y_scroll()
            .px(px(GRID_PADDING))
            .py(px(24.))
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(kinds);
        if let Some(dedup) = &self.model.dedup {
            content = content.child(
                section_card()
                    .flex()
                    .items_center()
                    .gap(px(40.))
                    .flex_wrap()
                    .child(metric("Groups", dedup.groups.to_string()))
                    .child(metric("Copies", dedup.copies.to_string()))
                    .child(metric("Space", human_bytes(dedup.bytes_reclaimable))),
            );
        }
        let total = self.review_total();
        if self.model.root.as_os_str().is_empty() {
            content = content.child(helper_text("Choose pictures folder"));
        } else if total == 0 {
            if self.model.dedup.is_none() {
                content = content.child(helper_text("Finding duplicates"));
            } else {
                content = content.child(helper_text("No duplicates"));
            }
        } else {
            let index = self.model.review_index.min(total - 1);
            if let Some((gi, ci)) = self.slide_target(index) {
                let group = self.model.review_groups[gi].clone();
                let copy = group.copies[ci].clone();
                let removed = group.remove.contains(&copy.path);
                let label = match group.kind.as_str() {
                    "exact" => "Same file",
                    "creation" => "Edited",
                    "resized" => "Resized",
                    "similar" => "Similar",
                    _ => "Video",
                };
                let keeper_panel = self
                    .review_preview(&group.keeper, "Keep", false)
                    .into_any_element();
                let copy_panel = self
                    .review_preview(&copy.path, "Duplicate", removed)
                    .into_any_element();
                content = content
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(
                                div()
                                    .px(px(14.))
                                    .py(px(6.))
                                    .rounded_full()
                                    .bg(rgb(active().surface_container))
                                    .text_size(px(14.))
                                    .child(label),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(format!("{} of {}", index + 1, total)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_stretch()
                            .gap(px(20.))
                            .child(keeper_panel)
                            .child(copy_panel),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                icon_button("review-prev", IconName::ArrowLeft, "Previous")
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.set_review_index(-1, cx)),
                                    ),
                            )
                            .child(
                                action_button(
                                    "review-keep",
                                    "Keep both",
                                    if removed {
                                        ButtonKind::Secondary
                                    } else {
                                        ButtonKind::Primary
                                    },
                                )
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.decide_review(false, cx)),
                                ),
                            )
                            .child(
                                action_button(
                                    "review-remove",
                                    "Remove copy",
                                    if removed {
                                        ButtonKind::Primary
                                    } else {
                                        ButtonKind::Secondary
                                    },
                                )
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.decide_review(true, cx)),
                                ),
                            )
                            .child(div().flex_1())
                            .child(
                                icon_button("review-next", IconName::ArrowRight, "Next").on_click(
                                    cx.listener(|this, _, _, cx| this.set_review_index(1, cx)),
                                ),
                            ),
                    );
                let selected = self.remove_selected_count();
                if selected > 0 {
                    content = content.child(
                        div().flex().justify_end().child(
                            action_button(
                                "remove-duplicates",
                                format!("Remove {selected} copies"),
                                ButtonKind::Primary,
                            )
                            .on_click(cx.listener(Self::ask_remove_duplicates)),
                        ),
                    );
                }
            }
        }
        content.into_any_element()
    }

    fn render_ai(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let tags = self.model.taxonomy.clone();
        let tag_cards = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .children(tags.into_iter().map(|tag| {
                let name = tag.name.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(18.))
                    .py(px(14.))
                    .rounded(px(RADIUS))
                    .bg(rgb(active().surface_container_low))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(tag.name),
                            )
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .text_color(rgb(active().on_surface_variant))
                                    .child(tag.prompts.join(", ")),
                            ),
                    )
                    .child(
                        icon_button("tag-remove", IconName::X, "Remove tag").on_click(
                            cx.listener(move |this, _, _, cx| this.remove_tag(name.clone(), cx)),
                        ),
                    )
            }));
        let mut content = div()
            .id("ai-scroll")
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_y_scroll()
            .px(px(GRID_PADDING))
            .py(px(24.))
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(section_heading("Tags"))
            .child(tag_cards)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(Input::new(&self.tag_name_input).w(px(180.)))
                    .child(Input::new(&self.tag_prompt_input).w(px(330.)))
                    .child(
                        action_button("tag-add", "Add tag", ButtonKind::Secondary)
                            .on_click(cx.listener(Self::add_tag)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .flex_wrap()
                    .child(
                        action_button("ai-fetch", "Download model", ButtonKind::Secondary)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.start_op(
                                    OpKind::ModelsFetch,
                                    |cancel| WorkerCmd::ModelsFetch { cancel },
                                    cx,
                                )
                            })),
                    )
                    .child(
                        action_button("ai-tag", "Tag photos", ButtonKind::Primary).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.start_op(
                                    OpKind::Classify,
                                    |cancel| WorkerCmd::TagPhotos { cancel },
                                    cx,
                                )
                            }),
                        ),
                    )
                    .child(
                        action_button("ai-copy", "Copy tagged", ButtonKind::Secondary).on_click(
                            cx.listener(|this, event, window, cx| {
                                this.ask_confirm(ConfirmAction::Organize, event, window, cx)
                            }),
                        ),
                    ),
            );
        if let Some(ai) = &self.model.ai {
            content = content.child(
                section_card()
                    .flex()
                    .items_center()
                    .gap(px(40.))
                    .flex_wrap()
                    .children(
                        ai.lines
                            .iter()
                            .map(|(label, value)| metric_box(label, value.clone())),
                    ),
            );
        }
        content.into_any_element()
    }

    fn render_history(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut content = div()
            .id("history-scroll")
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_y_scroll()
            .px(px(GRID_PADDING))
            .py(px(24.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(section_heading("History"));
        if let Some(undo) = &self.model.undo {
            content = content.child(helper_text(format!(
                "Restored {} · removed {} · {} errors",
                undo.restored, undo.removed, undo.errors
            )));
        }
        if self.model.operations.is_empty() {
            content = content.child(helper_text("No actions"));
        } else {
            let cards = self.model.operations.iter().map(|entry| {
                let (_status, color) = status_label(&entry.status);
                let op_id = entry.op_id.clone();
                let time = entry.ts.get(0..16).unwrap_or(&entry.ts);
                let status_text = match entry.status.as_str() {
                    "ok" => "Done",
                    "failed" => "Failed",
                    "restored" => "Restored",
                    _ => "Partial",
                };
                let mut card = section_card()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(17.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(operation_label(&entry.op)),
                            )
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .text_color(rgb(active().on_surface_variant))
                                    .child(format!(
                                        "{} files · {} failed · {}",
                                        entry.entries, entry.failed, time
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(color))
                            .child(status_text),
                    );
                if entry.reversible {
                    card = card.child(
                        action_button("undo-op", "Undo", ButtonKind::Secondary).on_click(
                            cx.listener(move |this, _, _, cx| this.request_undo(op_id.clone(), cx)),
                        ),
                    );
                }
                card.into_any_element()
            });
            content = content.child(div().flex().flex_col().gap(px(12.)).children(cards));
        }
        content.into_any_element()
    }

    fn render_settings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let folder_row = |label: &'static str, value: Option<&Path>| {
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .w(px(92.))
                        .text_size(px(15.))
                        .text_color(rgb(active().on_surface_variant))
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_size(px(15.))
                        .text_color(rgb(active().on_surface))
                        .child(
                            value
                                .map(|path| path.display().to_string())
                                .unwrap_or_else(|| "Not set".into()),
                        ),
                )
        };
        let swatches = [
            0x4A7C59u32,
            0x2F5FB8,
            0xB84A6A,
            0xc27a2b,
            0x6B4FC2,
            0x00897B,
        ]
        .into_iter()
        .enumerate()
        .map(|(index, seed)| {
            let selected = self.settings.seed_color == seed;
            div()
                .id(("swatch", index))
                .size(px(34.))
                .rounded_full()
                .cursor_pointer()
                .when(selected, |swatch| {
                    swatch.border_2().border_color(rgb(active().primary))
                })
                .bg(rgb(seed))
                .on_click(
                    cx.listener(move |this, _, window, cx| this.set_seed_color(seed, window, cx)),
                )
        });
        let card = div()
            .w(px(540.))
            .max_w(relative(0.92))
            .bg(rgb(active().surface_container_low))
            .rounded(px(RADIUS))
            .p(px(22.))
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(section_heading("Settings"))
                    .child(
                        action_button("settings-close", "Close", ButtonKind::Secondary)
                            .on_click(cx.listener(Self::close_overlays)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(section_heading("Theme"))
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
                    .gap(px(8.))
                    .child(section_heading("Dynamic color"))
                    .child(div().flex().items_center().gap(px(8.)).children(swatches)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(section_heading("Folders"))
                    .child(folder_row(
                        "Library",
                        self.settings.library_root.as_deref().or_else(|| {
                            (!self.model.root.as_os_str().is_empty())
                                .then_some(self.model.root.as_path())
                        }),
                    ))
                    .child(folder_row("Output", self.settings.out_dir.as_deref()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                action_button(
                                    "settings-library",
                                    "Library folder",
                                    ButtonKind::Secondary,
                                )
                                .on_click(cx.listener(Self::open_picker)),
                            )
                            .child(
                                action_button(
                                    "settings-output",
                                    "Output folder",
                                    ButtonKind::Secondary,
                                )
                                .on_click(cx.listener(Self::choose_output_click)),
                            ),
                    ),
            );
        div()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000055))
            .child(card)
            .into_any_element()
    }

    fn render_confirm_modal(&self, action: ConfirmAction, cx: &mut Context<Self>) -> AnyElement {
        let needs_output = matches!(
            action,
            ConfirmAction::ApplyDates | ConfirmAction::ApplyDedup | ConfirmAction::Organize
        );
        let has_output = self.settings.out_dir.is_some();
        let confirm_kind = if action == ConfirmAction::Undo {
            ButtonKind::Danger
        } else {
            ButtonKind::Primary
        };
        let mut card = div().flex().flex_col().gap(px(14.)).child(
            div()
                .text_size(px(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(active().on_surface))
                .child(action.title()),
        );
        if action == ConfirmAction::CleanDedup {
            card = card.child(helper_text(format!(
                "{} copies",
                self.remove_selected_count()
            )));
        }
        if needs_output {
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(rgb(active().on_surface_variant))
                            .child(
                                self.settings
                                    .out_dir
                                    .as_ref()
                                    .map(|path| path.display().to_string())
                                    .unwrap_or_else(|| "Choose output".into()),
                            ),
                    )
                    .child(
                        action_button("confirm-output", "Change", ButtonKind::Ghost)
                            .on_click(cx.listener(Self::choose_output_click)),
                    ),
            );
        }
        let actions = if needs_output && !has_output {
            div()
                .flex()
                .justify_end()
                .gap(px(8.))
                .child(
                    action_button("confirm-cancel", "Cancel", ButtonKind::Secondary)
                        .on_click(cx.listener(Self::cancel_confirm)),
                )
                .child(
                    action_button("confirm-output-only", "Choose output", ButtonKind::Primary)
                        .on_click(cx.listener(Self::choose_output_click)),
                )
        } else {
            div()
                .flex()
                .justify_end()
                .gap(px(8.))
                .child(
                    action_button("confirm-cancel", "Cancel", ButtonKind::Secondary)
                        .on_click(cx.listener(Self::cancel_confirm)),
                )
                .child(
                    action_button("confirm-ok", action.action(), confirm_kind)
                        .on_click(cx.listener(Self::confirm_action)),
                )
        };
        modal_overlay(card.child(actions)).into_any_element()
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
            Screen::Sort => self.render_sort(cx),
            Screen::Dedup => self.render_dedup(cx),
            Screen::Ai => self.render_ai(cx),
            Screen::History => self.render_history(cx),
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

#[derive(Clone, Copy)]
enum WindowButtonAction {
    Minimize,
    Maximize,
    Close,
}

fn window_button(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    action: WindowButtonAction,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .size(px(44.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_color(rgb(active().on_surface_variant))
        .hover(|style| style.bg(rgb(active().surface_container_high)))
        .aria_label(label)
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_click(move |_, window, _cx| match action {
            WindowButtonAction::Minimize => window.minimize_window(),
            WindowButtonAction::Maximize => window.zoom_window(),
            WindowButtonAction::Close => window.remove_window(),
        })
        .child(Icon::new(icon).size(px(18.)))
}

fn metric_box(label: &str, value: String) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .min_w(px(110.))
        .child(
            div()
                .text_size(px(14.))
                .text_color(rgb(active().on_surface_variant))
                .child(label.to_string()),
        )
        .child(
            div()
                .text_size(px(28.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(active().on_surface))
                .child(value),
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
                .text_size(px(14.))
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
        .bg(if selected {
            rgb(active().primary_container)
        } else {
            rgb(active().surface_container_low)
        })
        .rounded(px(RADIUS))
        .when(selected, |tile| {
            tile.border_2().border_color(rgb(active().primary))
        })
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
            .flex_col()
            .font_family(ui_font())
            .bg(rgb(active().surface))
            .text_color(rgb(active().on_surface))
            .on_action(cx.listener(Self::on_action_open_settings))
            .on_action(cx.listener(Self::on_action_close_overlay))
            .child(self.render_titlebar(cx))
            .child(self.render_body(window, cx));
        if self.menu_open && !self.settings_open && self.model.busy.is_none() {
            root = root.child(self.render_menu(cx));
        }
        if self.settings_open {
            root = root.child(self.render_settings(cx));
        }
        if self.about_open && !self.settings_open {
            root = root.child(self.render_about(cx));
        }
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
                dirs.home_dir().join("Pictures").join("sift-sorted")
            } else {
                PathBuf::from("sift-sorted")
            }
        });
    (data_dir, cache_dir, out_dir)
}

pub fn run(root: Option<PathBuf>, limit: usize) -> Result<(), String> {
    let (data_dir, cache_dir, default_out) = default_dirs();
    let settings = UiSettings::load(&data_dir.join("ui.settings.json"));
    let root = root.or(settings.library_root.clone());
    let out_dir = settings.out_dir.clone().unwrap_or(default_out);
    let library = match root {
        Some(root) => scan_media(&root, limit).map_err(|err| err.to_string())?,
        None => Library {
            root: PathBuf::new(),
            items: Vec::new(),
            total_found: 0,
        },
    };
    let config = CoreConfig::new(data_dir, cache_dir, out_dir);
    if !library.root.as_os_str().is_empty() {
        eprintln!(
            "sift-gpui: loaded {} of {} media from {}",
            library.items.len(),
            library.total_found,
            library.root.display()
        );
    }
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            install_theme(cx);
            cx.bind_keys([
                KeyBinding::new("ctrl-shift-s", OpenSettings, None),
                KeyBinding::new("escape", CloseOverlay, None),
            ]);
            let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: None,
                    appears_transparent: true,
                    ..Default::default()
                }),
                app_id: Some("sift-gpui".into()),
                window_decorations: Some(WindowDecorations::Client),
                app_owns_titlebar_drag: true,
                window_min_size: Some(size(px(900.), px(600.))),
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

        let operations = recv_until(&msg_rx, |msg| match msg {
            WorkerMsg::Sync { operations, .. }
                if operations.iter().any(|entry| entry.reversible) =>
            {
                Some(operations.clone())
            }
            _ => None,
        });
        let op_id = operations
            .iter()
            .find(|entry| entry.reversible)
            .unwrap()
            .op_id
            .clone();
        cmd_tx
            .send(WorkerCmd::UndoOperation {
                op_id,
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
        let operations = recv_until(&msg_rx, |msg| match msg {
            WorkerMsg::Sync { operations, .. }
                if operations.iter().any(|entry| entry.status == "restored") =>
            {
                Some(operations.clone())
            }
            _ => None,
        });
        assert!(operations.iter().any(|entry| entry.status == "restored"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
