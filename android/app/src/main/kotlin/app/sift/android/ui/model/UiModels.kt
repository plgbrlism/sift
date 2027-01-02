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

data class LibraryChoiceUi(
    val name: String,
    val path: String,
    val selected: Boolean,
)

data class DatePreset(
    val title: String,
    val meaning: String,
    val destinationExample: String,
    val default: Boolean = false,
)

data class EmptyDirsUi(
    val count: Int = 0,
    val dirs: List<String> = emptyList(),
)

enum class PlanAction { Move, Skip, Exclude, InPlace, Blocked }

enum class PlanKindUi { Sort, Clean, Undo }

data class DuplicateSummaryUi(
    val active: Boolean = false,
    val groups: Int = 0,
    val copies: Int = 0,
    val bytes: Long = 0,
)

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
    val createdLabel: String = "Created now",
    val libraryName: String = "Phone photos",
    val itemNoun: String = "files",
    val applyActionLabel: String? = null,
    val kind: PlanKindUi = PlanKindUi.Sort,
    val duplicates: DuplicateSummaryUi = DuplicateSummaryUi(),
) {
    val workCount: Int
        get() = maxOf(moveCount, if (duplicates.active) duplicates.copies else 0)
}

data class PlanGroupUi(
    val id: String,
    val label: String,
    val destination: String,
    val countLabel: String,
    val itemCount: Int = 0,
    val hasAttention: Boolean = false,
)

data class PlanItemUi(
    val id: String,
    val name: String,
    val currentFolder: String,
    val newFolder: String,
    val capture: String,
    val action: PlanAction,
    val sourcePath: String = "",
    val kind: String = "image",
    val extension: String = "",
    val sizeBytes: Long = 0,
)

data class PlanItemsPageUi(
    val items: List<PlanItemUi>,
    val total: Int,
    val nextCursor: Int?,
)

data class PlanCapabilities(
    val canRenameGroups: Boolean = true,
    val canSkipGroups: Boolean = true,
    val canToggleDuplicates: Boolean = false,
)

sealed interface PlanEdit {
    data class Exclude(val itemId: String) : PlanEdit
    data class Include(val itemId: String) : PlanEdit
    data class RenameGroup(val groupId: String, val name: String) : PlanEdit
    data class SkipGroup(val groupId: String) : PlanEdit
    data class RemoveExactDuplicates(val remove: Boolean) : PlanEdit
}

data class PlanEditResult(
    val summary: PlanSummaryUi,
    val error: String? = null,
    val message: String? = null,
)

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
    Archived("Archived"),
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
    val cleanPlanId: String = "",
    val operationId: String = "",
)

data class ArchivedDeletePreviewUi(
    val operationId: String,
    val title: String,
    val trashCount: Int,
    val trashBytes: Long,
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

enum class ReviewState { Keep, Remove, Undecided }

data class DuplicateCopyUi(
    val id: String,
    val name: String,
    val path: String,
    val sizeBytes: Long,
    val state: ReviewState = ReviewState.Undecided,
    val effective: ReviewState = ReviewState.Undecided,
    val effectiveNote: String? = null,
    val isKeeper: Boolean = false,
)

data class DuplicateGroupUi(
    val id: String,
    val keeper: DuplicateCopyUi,
    val copies: List<DuplicateCopyUi>,
    val copyCount: Int,
    val loadedCount: Int,
    val keepCount: Int,
    val removeCount: Int,
)

data class DuplicatePlanUi(
    val planId: String,
    val exactGroups: Int,
    val removeCount: Int,
    val createdLabel: String = "Created now",
)

data class CleanResultUi(
    val operationId: String,
    val copiesMoved: Int,
    val trashCount: Int,
)

data class HistoryPageUi(
    val operations: List<HistoryOperationUi>,
    val total: Int,
    val nextCursor: Int?,
)

data class DuplicateGroupsPageUi(
    val groups: List<DuplicateGroupUi>,
    val total: Int,
    val nextCursor: Int?,
)
