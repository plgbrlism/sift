package app.sift.android.data

import app.sift.android.ui.model.DatePreset
import app.sift.android.ui.model.HistoryFilter
import app.sift.android.ui.model.HistoryOperationUi
import app.sift.android.ui.model.LibrarySummary
import app.sift.android.ui.model.LibraryToolsSummary
import app.sift.android.ui.model.ModeRequest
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

    fun history(filter: HistoryFilter): List<HistoryOperationUi>
    fun operation(id: String): OperationDetailUi?
    fun archiveOperation(id: String)
    fun undoPlan(key: String): UndoPlanUi
    fun applyUndoPlan(plan: UndoPlanUi): String

    fun trash(): List<TrashItemUi>
    fun emptyTrash(ids: Set<String>): Int
    fun oneByOne(): OneByOneOptionsUi
    fun setIncludeSorted(enabled: Boolean): OneByOneOptionsUi
}
