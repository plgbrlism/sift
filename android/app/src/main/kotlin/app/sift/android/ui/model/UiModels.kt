package app.sift.android.ui.model

enum class ThemeMode { System, Light, Dark }

enum class LibraryStatus { Ready, MissingRoot, AccessRevoked, Busy, NewerState }

data class LibrarySummary(
    val name: String,
    val path: String,
    val fileCountLabel: String,
    val scanState: String,
    val status: LibraryStatus = LibraryStatus.Ready,
)

data class DatePreset(
    val title: String,
    val meaning: String,
    val destinationExample: String,
    val default: Boolean = false,
)

data class LibraryToolsSummary(
    val trashCount: Int,
    val trashSizeBytes: Long,
    val smartGroupsStatus: String = "Model not installed",
    val duplicatesText: String? = null,
)

enum class PlanAction { Move, Skip, Exclude, InPlace, Blocked }

enum class PlanKindUi { Sort, Clean, Undo }

data class PlanSummaryUi(
    val id: String,
    val title: String,
    val subtitle: String,
    val moveCount: Int,
    val inPlaceCount: Int,
    val skippedCount: Int,
    val excludedCount: Int,
    val blockedCount: Int,
    val warnings: List<String>,
    val stale: Boolean = false,
    val createdLabel: String = "Created just now",
    val libraryName: String = "Phone photos",
    val itemNoun: String = "files",
    val applyActionLabel: String? = null,
    val kind: PlanKindUi = PlanKindUi.Sort,
)

data class PlanGroupUi(
    val id: String,
    val label: String,
    val destination: String,
    val countLabel: String,
    val hasAttention: Boolean = false,
)

data class PlanItemUi(
    val id: String,
    val name: String,
    val currentFolder: String,
    val newFolder: String,
    val capture: String,
    val action: PlanAction,
)

data class PlanCapabilities(
    val canRenameGroups: Boolean = true,
    val canSkipGroups: Boolean = true,
    val canMergeGroups: Boolean = false,
    val canSplitEvents: Boolean = false,
    val canNameDays: Boolean = false,
)

sealed interface PlanEdit {
    data class Exclude(val itemId: String) : PlanEdit
    data class Include(val itemId: String) : PlanEdit
    data class RenameGroup(val groupId: String, val name: String) : PlanEdit
    data class SkipGroup(val groupId: String) : PlanEdit
    data class MergeGroups(val groupIds: List<String>, val name: String) : PlanEdit
    data class SplitGroup(val groupId: String) : PlanEdit
    data class DayName(val groupId: String, val name: String?) : PlanEdit
}

data class PlanEditResult(
    val summary: PlanSummaryUi,
    val error: String? = null,
    val message: String? = null,
)

enum class ConflictChoice { Unresolved, KeepInPlace, NewName }

data class UndoConflictUi(
    val id: String,
    val itemName: String,
    val originalFolder: String,
    val newName: String,
)

data class UndoBlockerUi(
    val operationId: String,
    val label: String,
    val detail: String,
)

data class UndoPlanUi(
    val key: String,
    val title: String,
    val summary: String,
    val moveCount: Int,
    val applyLabel: String,
    val conflicts: List<UndoConflictUi> = emptyList(),
    val blockers: List<UndoBlockerUi> = emptyList(),
    val items: List<PlanItemUi> = emptyList(),
)

enum class OperationStatus(val label: String) {
    Done("Done"),
    Undone("Undone"),
    PartiallyUndone("Partially undone"),
    Stopped("Stopped"),
    Interrupted("Interrupted"),
    Failed("Failed"),
}

data class HistoryOperationUi(
    val id: String,
    val type: String,
    val countLabel: String,
    val timeLabel: String,
    val status: OperationStatus,
    val libraryName: String = "Phone photos",
    val trashLabel: String? = null,
    val needsAttention: Boolean = false,
    val archived: Boolean = false,
)

enum class HistoryFilter(val label: String) {
    All("All"),
    NeedsAttention("Needs attention"),
    Undone("Undone"),
}

data class OperationErrorUi(
    val code: String,
    val plainText: String,
)

data class OperationDetailUi(
    val operation: HistoryOperationUi,
    val planType: String,
    val items: List<PlanItemUi>,
    val errors: List<OperationErrorUi>,
    val canUndo: Boolean = true,
    val canRedo: Boolean = false,
)

data class TrashItemUi(
    val id: String,
    val name: String,
    val originalPath: String,
    val sizeBytes: Long,
    val dateLabel: String,
)

data class TrashPageUi(
    val items: List<TrashItemUi>,
    val totalCount: Int,
    val totalBytes: Long,
    val nextOffset: Int? = null,
)

data class TrashEmptyPreviewUi(
    val count: Int,
    val bytes: Long,
)

enum class SortMode(val title: String, val detail: String) {
    Events("Events", "Groups photos by time gaps. You can name, merge, split, or skip groups."),
    Location("Location", "Groups photos by country and city from GPS metadata."),
    Camera("Camera", "Groups photos by camera make and model."),
    TypeSource("Type / source", "Groups media as Camera Photos, Screenshots, WhatsApp, Videos, or Other."),
    Extension("Extension", "Moves every file into extension folders. Review the plan first."),
    DateAllFiles("Date, all files", "Dates every file. Media uses capture date; other files use file time."),
}

enum class FileTimeSource(val label: String) {
    Modified("Modified time"),
    Created("Created time"),
}

enum class AnyFilesScheme(val label: String, val example: String) {
    WeekOfMonth("Week of month", "Sift/AnyFiles/2026-12/week-2"),
    Month("Month", "Sift/AnyFiles/2026-12"),
    Year("Year", "Sift/AnyFiles/2026"),
    BusyDays("Busy days", "Sift/AnyFiles/SmartDays/2026/12-December"),
}

sealed interface ModeOptions {
    data object None : ModeOptions
    data class Events(val gapHours: Int = 6, val minFiles: Int = 10) : ModeOptions
    data class DateAllFiles(
        val fileTimeSource: FileTimeSource = FileTimeSource.Modified,
        val scheme: AnyFilesScheme = AnyFilesScheme.WeekOfMonth,
    ) : ModeOptions
}

data class ModeRequest(val mode: SortMode, val options: ModeOptions = ModeOptions.None)

data class BusyDayUi(
    val date: String,
    val photoCount: Int,
    val folderPreview: String,
)

data class OneByOneSlotUi(
    val name: String,
    val path: String,
    val external: Boolean = false,
)

data class OneByOneOptionsUi(
    val includeSorted: Boolean = false,
    val defaultQueueCount: Int = 36,
    val sortedQueueCount: Int = 50,
    val slots: List<OneByOneSlotUi> = listOf(
        OneByOneSlotUi("Camera roll", "Pictures"),
        OneByOneSlotUi("Keep", "Keep"),
    ),
    val maxSlots: Int = 10,
) {
    val queueCount: Int get() = if (includeSorted) sortedQueueCount else defaultQueueCount
}

enum class QueuePreviewKind { Photo, Video, Placeholder }

data class OneByOneQueueItemUi(
    val id: String,
    val name: String,
    val path: String,
    val previewKind: QueuePreviewKind,
)

data class OneByOneSessionUi(
    val active: Boolean = false,
    val current: OneByOneQueueItemUi? = null,
    val position: Int = 0,
    val total: Int = 0,
    val movedCount: Int = 0,
    val canUndoLast: Boolean = false,
    val finished: Boolean = false,
    val message: String? = null,
)

data class OneByOneEditResult(
    val options: OneByOneOptionsUi? = null,
    val error: String? = null,
)

enum class DuplicateKind(val label: String) {
    Exact("Exact copies"),
    Creation("Creation date match"),
    Resized("Resized copy"),
    Similar("Similar photos"),
    Video("Video match"),
}

enum class ReviewState { Keep, Remove, Undecided }

data class DuplicateCopyUi(
    val id: String,
    val name: String,
    val path: String,
    val sizeBytes: Long,
    val resolution: String? = null,
    val matchDistance: Int? = null,
    val state: ReviewState = ReviewState.Undecided,
    val effective: ReviewState = ReviewState.Undecided,
    val effectiveNote: String? = null,
    val isKeeper: Boolean = false,
)

data class DuplicateGroupUi(
    val id: String,
    val kind: DuplicateKind,
    val keeper: DuplicateCopyUi,
    val copies: List<DuplicateCopyUi>,
    val copyCount: Int,
    val loadedCount: Int,
    val keepCount: Int,
    val removeCount: Int,
    val note: String? = null,
)

enum class DuplicateFilter(val label: String) {
    NeedsReview("Needs review"),
    ExactCopies("Exact copies"),
}

data class DuplicatePlanUi(
    val planId: String,
    val exactGroups: Int,
    val needsReviewGroups: Int,
    val removeCount: Int,
    val createdLabel: String = "Created just now",
)

data class CleanResultUi(
    val operationId: String,
    val copiesMoved: Int,
    val trashCount: Int,
)

data class SmartGroupUi(
    val id: String,
    val label: String,
    val paths: List<String>,
)
