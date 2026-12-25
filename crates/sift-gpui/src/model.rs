//! Headless view model for the GPUI desktop MVP. No GPUI types here.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Screen {
    Library,
    Overview,
    Plan,
    History,
    Settings,
}

impl Screen {
    pub const ALL: [Screen; 5] = [
        Screen::Library,
        Screen::Overview,
        Screen::Plan,
        Screen::History,
        Screen::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Screen::Library => "Library",
            Screen::Overview => "Overview",
            Screen::Plan => "Plan",
            Screen::History => "History",
            Screen::Settings => "Settings",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanTab {
    Dates,
    Duplicates,
    Review,
}

impl PlanTab {
    pub const ALL: [PlanTab; 3] = [PlanTab::Dates, PlanTab::Duplicates, PlanTab::Review];

    pub fn label(self) -> &'static str {
        match self {
            PlanTab::Dates => "Dates",
            PlanTab::Duplicates => "Duplicates",
            PlanTab::Review => "Review",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GranularityChoice {
    Year,
    Month,
    Week,
}

impl GranularityChoice {
    pub const ALL: [GranularityChoice; 3] = [
        GranularityChoice::Year,
        GranularityChoice::Month,
        GranularityChoice::Week,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GranularityChoice::Year => "Year",
            GranularityChoice::Month => "Month",
            GranularityChoice::Week => "Week",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpKind {
    Scan,
    PlanDates,
    ApplyDates,
    PlanDedup,
    ApplyDedup,
    Review,
    Undo,
}

impl OpKind {
    pub fn label(self) -> &'static str {
        match self {
            OpKind::Scan => "Scan root",
            OpKind::PlanDates => "Plan date sort",
            OpKind::ApplyDates => "Apply date sort",
            OpKind::PlanDedup => "Plan duplicates",
            OpKind::ApplyDedup => "Apply duplicate staging",
            OpKind::Review => "Generate review page",
            OpKind::Undo => "Undo journaled moves",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmAction {
    ApplyDates,
    ApplyDedup,
    Undo,
}

impl ConfirmAction {
    pub fn title(self) -> &'static str {
        match self {
            ConfirmAction::ApplyDates => "Apply date sort?",
            ConfirmAction::ApplyDedup => "Stage duplicate copies?",
            ConfirmAction::Undo => "Undo journaled moves?",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            ConfirmAction::ApplyDates => {
                "Moves verified media into dated output folders. Reversible from History."
            }
            ConfirmAction::ApplyDedup => {
                "Moves duplicate copies into reversible staging. Keepers stay in place."
            }
            ConfirmAction::Undo => {
                "Restores staged moves and removes sift-created files after hash checks."
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiError {
    pub code: String,
    pub message: String,
}

impl UiError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgressUpdate {
    pub op: OpKind,
    pub phase: String,
    pub done: u64,
    pub total: u64,
    pub unit: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanSummary {
    pub files_found: usize,
    pub images: usize,
    pub videos: usize,
    pub hashed: usize,
    pub reused: usize,
    pub hardlinked: usize,
    pub skipped_unsupported: usize,
    pub errors: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelineSummary {
    pub applied: bool,
    pub total_files: usize,
    pub dated: usize,
    pub undated: usize,
    pub groups: usize,
    pub placed: usize,
    pub copied: usize,
    pub hardlinked: usize,
    pub skipped: usize,
    pub skipped_dedup: usize,
    pub errors: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DedupSummary {
    pub groups: usize,
    pub copies: usize,
    pub bytes_reclaimable: i64,
    pub review_groups: usize,
    pub errors: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApplySummary {
    pub groups: usize,
    pub placed: usize,
    pub skipped: usize,
    pub conflicts: usize,
    pub hardlinked: usize,
    pub copied: usize,
    pub bytes: i64,
    pub errors: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewSummary {
    pub groups: usize,
    pub copies: usize,
    pub thumbs_ok: usize,
    pub thumbs_missing: usize,
    pub html: String,
    pub decisions_path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndoSummary {
    pub removed: usize,
    pub restored: usize,
    pub skipped: usize,
    pub errors: usize,
    pub elapsed_ms: u128,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistorySummary {
    pub id: i64,
    pub ts: String,
    pub op: String,
    pub kind: String,
    pub status: String,
    pub src: String,
    pub dst: String,
    pub hash: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverviewSummary {
    pub files: i64,
    pub images: i64,
    pub videos: i64,
    pub unique_hashes: i64,
    pub media_hashes: i64,
    pub roots: Vec<(String, String)>,
    pub dedup_groups: usize,
    pub dedup_copies: usize,
    pub dedup_review_groups: usize,
    pub dedup_bytes_reclaimable: i64,
    pub dates_files: usize,
    pub dates_dated: usize,
    pub dates_undated: usize,
    pub history_entries: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiPayload {
    Scanned(ScanSummary),
    Dates(TimelineSummary),
    DedupPlanned(DedupSummary),
    DedupApplied(ApplySummary),
    Reviewed(ReviewSummary),
    Undone(UndoSummary),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppModel {
    pub screen: Screen,
    pub plan_tab: PlanTab,
    pub granularity: GranularityChoice,
    pub root: PathBuf,
    pub out_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub ready: bool,
    pub busy: Option<ProgressUpdate>,
    pub confirm: Option<ConfirmAction>,
    pub error: Option<UiError>,
    pub last_result: Option<String>,
    pub recovery_note: Option<String>,
    pub scan: Option<ScanSummary>,
    pub dates: Option<TimelineSummary>,
    pub dedup: Option<DedupSummary>,
    pub apply: Option<ApplySummary>,
    pub review: Option<ReviewSummary>,
    pub undo: Option<UndoSummary>,
    pub overview: Option<OverviewSummary>,
    pub history: Vec<HistorySummary>,
}

impl AppModel {
    pub fn new(root: PathBuf, out_dir: PathBuf, data_dir: PathBuf, cache_dir: PathBuf) -> Self {
        Self {
            screen: Screen::Library,
            plan_tab: PlanTab::Dates,
            granularity: GranularityChoice::Month,
            root,
            out_dir,
            data_dir,
            cache_dir,
            ready: false,
            busy: None,
            confirm: None,
            error: None,
            last_result: None,
            recovery_note: None,
            scan: None,
            dates: None,
            dedup: None,
            apply: None,
            review: None,
            undo: None,
            overview: None,
            history: Vec::new(),
        }
    }

    pub fn navigate(&mut self, screen: Screen) {
        self.screen = screen;
        self.confirm = None;
    }

    pub fn set_plan_tab(&mut self, tab: PlanTab) {
        self.plan_tab = tab;
        self.confirm = None;
    }

    pub fn set_granularity(&mut self, granularity: GranularityChoice) {
        self.granularity = granularity;
    }

    pub fn set_root(&mut self, root: PathBuf) {
        self.root = root;
        self.scan = None;
        self.dates = None;
        self.dedup = None;
        self.apply = None;
        self.review = None;
        self.undo = None;
        self.error = None;
        self.confirm = None;
    }

    pub fn engine_opened(&mut self, recovery_note: Option<String>) {
        self.ready = true;
        self.recovery_note = recovery_note;
        if self
            .error
            .as_ref()
            .is_some_and(|e| e.code == "catalog_busy")
        {
            self.error = None;
        }
    }

    pub fn engine_failed(&mut self, error: UiError) {
        self.ready = false;
        self.error = Some(error);
    }

    pub fn begin_op(&mut self, op: OpKind) -> bool {
        if self.busy.is_some() || !self.ready {
            return false;
        }
        self.confirm = None;
        self.error = None;
        self.last_result = None;
        self.busy = Some(ProgressUpdate {
            op,
            phase: "start".into(),
            done: 0,
            total: 0,
            unit: "items".into(),
            message: op.label().into(),
        });
        true
    }

    pub fn on_progress(&mut self, update: ProgressUpdate) {
        if self.busy.is_some() {
            self.busy = Some(update);
        }
    }

    pub fn finish_op(&mut self, op: OpKind, result: Result<UiPayload, UiError>) {
        self.busy = None;
        match result {
            Ok(payload) => {
                self.error = None;
                self.last_result = Some(self.apply_payload(payload));
            }
            Err(err) => {
                if err.code == "cancelled" {
                    self.last_result = Some(format!("{} cancelled", op.label()));
                    self.error = None;
                } else {
                    self.error = Some(err);
                }
            }
        }
    }

    fn apply_payload(&mut self, payload: UiPayload) -> String {
        match payload {
            UiPayload::Scanned(scan) => {
                let message = format!(
                    "scan: {} media ({} images, {} videos), {} hashed, {} reused, {} errors",
                    scan.files_found,
                    scan.images,
                    scan.videos,
                    scan.hashed,
                    scan.reused,
                    scan.errors
                );
                self.scan = Some(scan);
                message
            }
            UiPayload::Dates(timeline) => {
                let action = if timeline.applied { "moved" } else { "planned" };
                let message = if timeline.applied {
                    format!(
                        "dates applied: {} files, {} dated, {} undated, {} groups, {} moved, {} errors",
                        timeline.total_files,
                        timeline.dated,
                        timeline.undated,
                        timeline.groups,
                        timeline.placed,
                        timeline.errors
                    )
                } else {
                    format!(
                        "dates plan: {} files, {} dated, {} undated, {} groups, {} ready to move, {} errors",
                        timeline.total_files,
                        timeline.dated,
                        timeline.undated,
                        timeline.groups,
                        timeline.groups,
                        timeline.errors
                    )
                };
                let message = format!("{message} ({action})");
                self.dates = Some(timeline);
                message
            }
            UiPayload::DedupPlanned(dedup) => {
                let message = format!(
                    "dedup plan: {} groups ({} review-only), {} removable copies, {} bytes, {} errors",
                    dedup.groups,
                    dedup.review_groups,
                    dedup.copies,
                    dedup.bytes_reclaimable,
                    dedup.errors
                );
                self.dedup = Some(dedup);
                message
            }
            UiPayload::DedupApplied(apply) => {
                let message = format!(
                    "dedup apply: {} placed ({} linked, {} copied), {} skipped, {} conflicts, {} errors",
                    apply.placed,
                    apply.hardlinked,
                    apply.copied,
                    apply.skipped,
                    apply.conflicts,
                    apply.errors
                );
                self.apply = Some(apply);
                message
            }
            UiPayload::Reviewed(review) => {
                let message = format!(
                    "review: {} groups, {} copies, {} previews ({} unavailable) -> {}",
                    review.groups,
                    review.copies,
                    review.thumbs_ok,
                    review.thumbs_missing,
                    review.html
                );
                self.review = Some(review);
                message
            }
            UiPayload::Undone(undo) => {
                let message = format!(
                    "undo: restored {}, removed {}, skipped {}, {} errors in {} ms",
                    undo.restored, undo.removed, undo.skipped, undo.errors, undo.elapsed_ms
                );
                self.undo = Some(undo);
                message
            }
        }
    }

    pub fn apply_sync(&mut self, overview: OverviewSummary, history: Vec<HistorySummary>) {
        self.overview = Some(overview);
        self.history = history;
    }

    pub fn request_confirm(&mut self, action: ConfirmAction) {
        if self.busy.is_none() && self.ready {
            self.confirm = Some(action);
        }
    }

    pub fn clear_confirm(&mut self) {
        self.confirm = None;
    }

    pub fn clear_error(&mut self) {
        self.error = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> AppModel {
        AppModel::new(
            PathBuf::from("/photos"),
            PathBuf::from("/out"),
            PathBuf::from("/data"),
            PathBuf::from("/cache"),
        )
    }

    #[test]
    fn screen_navigation_and_confirmation_reset() {
        let mut m = model();
        m.engine_opened(None);
        m.navigate(Screen::Plan);
        m.set_plan_tab(PlanTab::Duplicates);
        m.request_confirm(ConfirmAction::ApplyDedup);
        assert_eq!(m.confirm, Some(ConfirmAction::ApplyDedup));
        m.navigate(Screen::History);
        assert_eq!(m.confirm, None);
        assert_eq!(m.screen, Screen::History);
    }

    #[test]
    fn operation_progress_and_payload_update_state() {
        let mut m = model();
        m.engine_opened(None);
        assert!(m.begin_op(OpKind::PlanDates));
        assert!(!m.begin_op(OpKind::Scan));
        m.on_progress(ProgressUpdate {
            op: OpKind::PlanDates,
            phase: "group".into(),
            done: 5,
            total: 10,
            unit: "files".into(),
            message: "group 5/10".into(),
        });
        assert_eq!(m.busy.as_ref().unwrap().done, 5);
        m.finish_op(
            OpKind::PlanDates,
            Ok(UiPayload::Dates(TimelineSummary {
                applied: false,
                total_files: 10,
                dated: 9,
                undated: 1,
                groups: 2,
                placed: 0,
                copied: 0,
                hardlinked: 0,
                skipped: 0,
                skipped_dedup: 0,
                errors: 0,
            })),
        );
        assert!(m.busy.is_none());
        assert!(m.last_result.as_deref().unwrap().contains("dates plan"));
        assert_eq!(m.dates.as_ref().unwrap().groups, 2);
    }

    #[test]
    fn cancellation_and_errors_clear_busy_and_confirm_blocks_while_busy() {
        let mut m = model();
        m.engine_opened(None);
        m.begin_op(OpKind::ApplyDates);
        m.request_confirm(ConfirmAction::Undo);
        assert_eq!(m.confirm, None);
        m.finish_op(
            OpKind::ApplyDates,
            Err(UiError::new("cancelled", "operation cancelled")),
        );
        assert!(m.error.is_none());
        assert!(m.last_result.as_deref().unwrap().contains("cancelled"));
        m.begin_op(OpKind::Scan);
        m.finish_op(
            OpKind::Scan,
            Err(UiError::new("catalog_busy", "catalog busy")),
        );
        assert_eq!(m.error.as_ref().unwrap().code, "catalog_busy");
        m.confirm = None;
        m.engine_opened(None);
        assert!(m.error.is_none());
    }

    #[test]
    fn sync_replaces_overview_and_history() {
        let mut m = model();
        m.apply_sync(
            OverviewSummary {
                files: 3,
                images: 3,
                videos: 0,
                unique_hashes: 2,
                media_hashes: 2,
                roots: vec![("root".into(), "/photos".into())],
                dedup_groups: 1,
                dedup_copies: 1,
                dedup_review_groups: 0,
                dedup_bytes_reclaimable: 4,
                dates_files: 3,
                dates_dated: 3,
                dates_undated: 0,
                history_entries: 2,
            },
            vec![HistorySummary {
                id: 1,
                ts: "now".into(),
                op: "move:dates:2024-01".into(),
                kind: "2024-01".into(),
                status: "ok".into(),
                src: "/a".into(),
                dst: "/b".into(),
                hash: "h".into(),
            }],
        );
        assert_eq!(m.overview.as_ref().unwrap().files, 3);
        assert_eq!(m.history.len(), 1);
    }
}
