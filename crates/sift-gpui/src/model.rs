//! Headless view model for the GPUI desktop MVP. No GPUI types here.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Screen {
    Library,
    Sort,
    Dedup,
    Ai,
    History,
}

impl Screen {
    pub fn available() -> &'static [Screen] {
        #[cfg(feature = "semantic")]
        {
            &[
                Screen::Library,
                Screen::Dedup,
                Screen::Sort,
                Screen::Ai,
                Screen::History,
            ]
        }
        #[cfg(not(feature = "semantic"))]
        {
            &[
                Screen::Library,
                Screen::Dedup,
                Screen::Sort,
                Screen::History,
            ]
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Screen::Library => "Photos",
            Screen::Sort => "Dates",
            Screen::Dedup => "Duplicates",
            Screen::Ai => "Tags",
            Screen::History => "History",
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
    Clean,
    Review,
    Undo,
    Audit,
    Doctor,
    ModelsFetch,
    Embed,
    Cluster,
    Classify,
    OrganizePlan,
    OrganizeApply,
}

impl OpKind {
    pub fn label(self) -> &'static str {
        match self {
            OpKind::Scan => "Scan",
            OpKind::PlanDates => "Preview dates",
            OpKind::ApplyDates => "Sort files",
            OpKind::PlanDedup => "Find duplicates",
            OpKind::ApplyDedup => "Keep copies",
            OpKind::Clean => "Remove duplicates",
            OpKind::Review => "Load review",
            OpKind::Undo => "Undo",
            OpKind::Audit => "Audit",
            OpKind::Doctor => "Doctor",
            OpKind::ModelsFetch => "Download model",
            OpKind::Embed => "Prepare model",
            OpKind::Cluster => "Visual groups",
            OpKind::Classify => "Tag photos",
            OpKind::OrganizePlan => "Preview tags",
            OpKind::OrganizeApply => "Copy tagged",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmAction {
    ApplyDates,
    ApplyDedup,
    CleanDedup,
    Organize,
    Undo,
}

impl ConfirmAction {
    pub fn title(self) -> &'static str {
        match self {
            ConfirmAction::ApplyDates => "Sort files?",
            ConfirmAction::ApplyDedup => "Keep copies?",
            ConfirmAction::CleanDedup => "Remove duplicates?",
            ConfirmAction::Organize => "Copy tagged?",
            ConfirmAction::Undo => "Undo action?",
        }
    }

    pub fn action(self) -> &'static str {
        match self {
            ConfirmAction::ApplyDates => "Sort files",
            ConfirmAction::ApplyDedup => "Keep copies",
            ConfirmAction::CleanDedup => "Remove copies",
            ConfirmAction::Organize => "Copy tagged",
            ConfirmAction::Undo => "Undo",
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
pub struct CleanSummary {
    pub applied: bool,
    pub groups: usize,
    pub planned: usize,
    pub moved: usize,
    pub skipped: usize,
    pub bytes_moved: i64,
    pub errors: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiSummary {
    pub step: String,
    pub lines: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewCopyView {
    pub path: String,
    pub size: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewGroupView {
    pub id: String,
    pub kind: String,
    pub keeper: String,
    pub keeper_size: i64,
    pub copies: Vec<ReviewCopyView>,
    pub remove: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaxonomyTag {
    pub name: String,
    pub prompts: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistorySummary {
    pub op_id: String,
    pub ts: String,
    pub op: String,
    pub kind: String,
    pub status: String,
    pub entries: usize,
    pub failed: usize,
    pub restored: usize,
    pub reversible: bool,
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
    Cleaned(CleanSummary),
    Ai(AiSummary),
    Notice(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppModel {
    pub screen: Screen,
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
    pub clean: Option<CleanSummary>,
    pub ai: Option<AiSummary>,
    pub overview: Option<OverviewSummary>,
    pub operations: Vec<HistorySummary>,
    pub review_groups: Vec<ReviewGroupView>,
    pub review_index: usize,
    pub taxonomy: Vec<TaxonomyTag>,
}

impl AppModel {
    pub fn new(root: PathBuf, out_dir: PathBuf, data_dir: PathBuf, cache_dir: PathBuf) -> Self {
        Self {
            screen: Screen::Library,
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
            clean: None,
            ai: None,
            overview: None,
            operations: Vec::new(),
            review_groups: Vec::new(),
            review_index: 0,
            taxonomy: Vec::new(),
        }
    }

    pub fn navigate(&mut self, screen: Screen) {
        self.screen = screen;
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
        self.clean = None;
        self.ai = None;
        self.review_groups.clear();
        self.review_index = 0;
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
                self.scan = Some(scan);
                "Scan finished".into()
            }
            UiPayload::Dates(timeline) => {
                let message = if timeline.applied {
                    "Sort finished".into()
                } else {
                    "Date preview ready".into()
                };
                self.dates = Some(timeline);
                message
            }
            UiPayload::DedupPlanned(dedup) => {
                self.dedup = Some(dedup);
                "Duplicates ready".into()
            }
            UiPayload::DedupApplied(apply) => {
                self.apply = Some(apply);
                "Copies kept".into()
            }
            UiPayload::Reviewed(review) => {
                self.review = Some(review);
                "Review ready".into()
            }
            UiPayload::Undone(undo) => {
                self.undo = Some(undo);
                "Undo finished".into()
            }
            UiPayload::Cleaned(clean) => {
                self.clean = Some(clean);
                "Duplicates removed".into()
            }
            UiPayload::Ai(ai) => {
                let message = format!("{} · {} items", ai.step, ai.lines.len());
                self.ai = Some(ai);
                message
            }
            UiPayload::Notice(notice) => notice,
        }
    }

    pub fn apply_sync(&mut self, overview: OverviewSummary, operations: Vec<HistorySummary>) {
        self.overview = Some(overview);
        self.operations = operations;
    }

    pub fn set_review_groups(&mut self, groups: Vec<ReviewGroupView>) {
        self.review_groups = groups;
        self.review_index = 0;
    }

    pub fn set_taxonomy(&mut self, tags: Vec<TaxonomyTag>) {
        self.taxonomy = tags;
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
        m.navigate(Screen::Dedup);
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
        assert_eq!(m.last_result.as_deref(), Some("Date preview ready"));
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
                op_id: "op-1".into(),
                ts: "now".into(),
                op: "move:dates:2024-01".into(),
                kind: "2024-01".into(),
                status: "ok".into(),
                entries: 3,
                failed: 0,
                restored: 0,
                reversible: true,
            }],
        );
        assert_eq!(m.overview.as_ref().unwrap().files, 3);
        assert_eq!(m.operations.len(), 1);
    }
}
