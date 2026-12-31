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
)

enum class PlanAction { Move, Skip, Exclude, InPlace, Blocked }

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

data class OneByOneOptionsUi(
    val includeSorted: Boolean = false,
    val defaultQueueCount: Int = 36,
    val sortedQueueCount: Int = 50,
    val slots: List<String> = listOf("Camera roll", "Keep"),
    val maxSlots: Int = 10,
) {
    val queueCount: Int get() = if (includeSorted) sortedQueueCount else defaultQueueCount
}
