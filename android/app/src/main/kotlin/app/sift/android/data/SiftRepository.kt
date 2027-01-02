package app.sift.android.data

import app.sift.android.ui.model.ArchivedDeletePreviewUi
import app.sift.android.ui.model.DatePreset
import app.sift.android.ui.model.HistoryFilter
import app.sift.android.ui.model.HistoryOperationUi
import app.sift.android.ui.model.HistoryPageUi
import app.sift.android.ui.model.DuplicateGroupsPageUi
import app.sift.android.ui.model.EmptyDirsUi
import app.sift.android.ui.model.LibrarySummary
import app.sift.android.ui.model.CleanResultUi
import app.sift.android.ui.model.DuplicateGroupUi
import app.sift.android.ui.model.DuplicatePlanUi
import app.sift.android.ui.model.ReviewState
import app.sift.android.ui.model.TrashEmptyPreviewUi
import app.sift.android.ui.model.TrashPageUi
import app.sift.android.ui.model.OperationDetailUi
import app.sift.android.ui.model.PlanCapabilities
import app.sift.android.ui.model.PlanEdit
import app.sift.android.ui.model.PlanEditResult
import app.sift.android.ui.model.PlanGroupUi
import app.sift.android.ui.model.PlanItemUi
import app.sift.android.ui.model.PlanItemsPageUi
import app.sift.android.ui.model.PlanSummaryUi
import app.sift.android.ui.model.TrashItemUi
import app.sift.android.ui.model.UndoPlanUi

interface SiftRepository {
    fun library(): LibrarySummary
    fun presets(): List<DatePreset>

    fun plan(): PlanSummaryUi
    fun planGroups(): List<PlanGroupUi>
    fun planItems(groupId: String): List<PlanItemUi>
    fun planItemsPage(groupId: String, cursor: Int, limit: Int): PlanItemsPageUi
    fun planCapabilities(): PlanCapabilities
    fun previewEdit(edit: PlanEdit): PlanSummaryUi
    fun editPlan(edit: PlanEdit): PlanEditResult
    fun createSorterPlan(rule: String, includeAllFiles: Boolean): PlanSummaryUi

    fun history(filter: HistoryFilter): List<HistoryOperationUi>
    fun historyPage(filter: HistoryFilter, cursor: Int, limit: Int): HistoryPageUi
    fun operation(id: String): OperationDetailUi?
    fun archiveOperation(id: String)
    fun unarchiveOperation(id: String)
    fun archivedDeletePreview(id: String): ArchivedDeletePreviewUi
    fun deleteArchivedOperation(id: String): ArchivedDeletePreviewUi
    fun undoPlan(key: String): UndoPlanUi
    fun applyUndoPlan(plan: UndoPlanUi): String

    fun trash(): List<TrashItemUi>
    fun emptyTrash(ids: Set<String>): Int
    fun trashPage(offset: Int = 0, limit: Int = 50): TrashPageUi
    fun trashEmptyPreview(ids: Set<String>?): TrashEmptyPreviewUi
    fun emptyAllTrash(): Int
    fun trashRestorePlan(ids: Set<String>): UndoPlanUi
    fun duplicatePlan(): DuplicatePlanUi?
    fun planDuplicates(): DuplicatePlanUi
    fun duplicateGroups(): List<DuplicateGroupUi>
    fun loadMoreDuplicateCopies(groupId: String)
    fun loadMoreDuplicateGroups()
    fun hasMoreDuplicateGroups(): Boolean
    fun decideDuplicate(groupId: String, copyId: String, state: ReviewState)
    fun keepAllDuplicates(groupId: String)
    fun removeAllExactDuplicates(groupId: String)
    fun createCleanPlan(): PlanSummaryUi
    fun applyCleanPlan(): CleanResultUi
    fun emptyDirsPreview(): EmptyDirsUi
    fun cleanEmptyDirs(): EmptyDirsUi
}
