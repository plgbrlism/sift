package app.sift.android.data

import app.sift.android.ui.model.DatePreset
import app.sift.android.ui.model.HistoryFilter
import app.sift.android.ui.model.HistoryOperationUi
import app.sift.android.ui.model.LibrarySummary
import app.sift.android.ui.model.LibraryToolsSummary
import app.sift.android.ui.model.BusyDayUi
import app.sift.android.ui.model.CleanResultUi
import app.sift.android.ui.model.DuplicateFilter
import app.sift.android.ui.model.DuplicateGroupUi
import app.sift.android.ui.model.DuplicatePlanUi
import app.sift.android.ui.model.ReviewState
import app.sift.android.ui.model.SmartGroupUi
import app.sift.android.ui.model.TrashEmptyPreviewUi
import app.sift.android.ui.model.TrashPageUi
import app.sift.android.ui.model.ModeRequest
import app.sift.android.ui.model.OneByOneEditResult
import app.sift.android.ui.model.OneByOneSessionUi
import app.sift.android.ui.model.OneByOneOptionsUi
import app.sift.android.ui.model.OperationDetailUi
import app.sift.android.ui.model.PlanCapabilities
import app.sift.android.ui.model.PlanEdit
import app.sift.android.ui.model.PlanEditResult
import app.sift.android.ui.model.PlanGroupUi
import app.sift.android.ui.model.PlanItemUi
import app.sift.android.ui.model.PlanSummaryUi
import app.sift.android.ui.model.TrashItemUi
import app.sift.android.ui.model.UndoPlanUi

interface SiftRepository {
    fun library(): LibrarySummary
    fun presets(): List<DatePreset>
    fun libraryTools(): LibraryToolsSummary

    fun plan(): PlanSummaryUi
    fun planGroups(): List<PlanGroupUi>
    fun planItems(groupId: String): List<PlanItemUi>
    fun planCapabilities(): PlanCapabilities
    fun previewEdit(edit: PlanEdit): PlanSummaryUi
    fun editPlan(edit: PlanEdit): PlanEditResult
    fun createPlan(request: ModeRequest): PlanSummaryUi
    fun busyDays(): List<BusyDayUi>
    fun createBusyDaysPlan(dayNames: Map<String, String>): PlanSummaryUi

    fun history(filter: HistoryFilter): List<HistoryOperationUi>
    fun operation(id: String): OperationDetailUi?
    fun archiveOperation(id: String)
    fun undoPlan(key: String): UndoPlanUi
    fun applyUndoPlan(plan: UndoPlanUi): String

    fun trash(): List<TrashItemUi>
    fun emptyTrash(ids: Set<String>): Int
    fun oneByOne(): OneByOneOptionsUi
    fun setIncludeSorted(enabled: Boolean): OneByOneOptionsUi
    fun addOneByOneSlot(name: String, path: String): OneByOneEditResult
    fun removeOneByOneSlot(name: String): OneByOneOptionsUi
    fun oneByOneSession(): OneByOneSessionUi
    fun startOneByOne(): OneByOneSessionUi
    fun oneByOneMove(slotName: String): OneByOneSessionUi
    fun oneByOneNotNeeded(): OneByOneSessionUi
    fun oneByOneSkip(): OneByOneSessionUi
    fun oneByOnePrevious(): OneByOneSessionUi
    fun oneByOneUndoLast(): OneByOneSessionUi
    fun finishOneByOne(): OneByOneSessionUi

    fun trashPage(offset: Int = 0, limit: Int = 50): TrashPageUi
    fun trashEmptyPreview(ids: Set<String>?): TrashEmptyPreviewUi
    fun emptyAllTrash(): Int
    fun trashRestorePlan(ids: Set<String>): UndoPlanUi
    fun duplicatePlan(): DuplicatePlanUi?
    fun planDuplicates(): DuplicatePlanUi
    fun duplicateGroups(filter: DuplicateFilter): List<DuplicateGroupUi>
    fun loadMoreDuplicateCopies(groupId: String)
    fun decideDuplicate(groupId: String, copyId: String, state: ReviewState)
    fun keepAllDuplicates(groupId: String)
    fun removeAllExactDuplicates(groupId: String)
    fun createCleanPlan(): PlanSummaryUi
    fun applyCleanPlan(): CleanResultUi
    fun semanticIndex(): String
    fun semanticGroups(): List<SmartGroupUi>
    fun materializeGroup(group: SmartGroupUi, copy: Boolean): PlanSummaryUi
}
