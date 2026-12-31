package app.sift.android.data

import app.sift.android.ui.model.DatePreset
import app.sift.android.ui.model.HistoryFilter
import app.sift.android.ui.model.HistoryOperationUi
import app.sift.android.ui.model.LibraryStatus
import app.sift.android.ui.model.LibrarySummary
import app.sift.android.ui.model.LibraryToolsSummary
import app.sift.android.ui.model.BusyDayUi
import app.sift.android.ui.model.CleanResultUi
import app.sift.android.ui.model.DuplicateCopyUi
import app.sift.android.ui.model.DuplicateFilter
import app.sift.android.ui.model.DuplicateGroupUi
import app.sift.android.ui.model.DuplicateKind
import app.sift.android.ui.model.DuplicatePlanUi
import app.sift.android.ui.model.ReviewState
import app.sift.android.ui.model.SmartGroupUi
import app.sift.android.ui.model.TrashEmptyPreviewUi
import app.sift.android.ui.model.TrashPageUi
import app.sift.android.ui.model.ModeOptions
import app.sift.android.ui.model.ModeRequest
import app.sift.android.ui.model.SortMode
import app.sift.android.ui.model.OneByOneEditResult
import app.sift.android.ui.model.OneByOneOptionsUi
import app.sift.android.ui.model.OneByOneQueueItemUi
import app.sift.android.ui.model.OneByOneSessionUi
import app.sift.android.ui.model.OneByOneSlotUi
import app.sift.android.ui.model.QueuePreviewKind
import app.sift.android.ui.model.OperationDetailUi
import app.sift.android.ui.model.OperationErrorUi
import app.sift.android.ui.model.OperationStatus
import app.sift.android.ui.model.PlanAction
import app.sift.android.ui.model.PlanCapabilities
import app.sift.android.ui.model.PlanEdit
import app.sift.android.ui.model.PlanEditResult
import app.sift.android.ui.model.PlanGroupUi
import app.sift.android.ui.model.PlanItemUi
import app.sift.android.ui.model.PlanSummaryUi
import app.sift.android.ui.model.TrashItemUi
import app.sift.android.ui.model.UndoBlockerUi
import app.sift.android.ui.model.UndoConflictUi
import app.sift.android.ui.model.UndoPlanUi
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.Locale

data class ApplyResult(
    val state: String,
    val moved: Long,
    val skipped: Long,
    val failed: Long,
    val operationId: String?,
    val errors: List<String>,
)

class NativeSiftRepository private constructor(
    private val handle: Long,
    private val root: String,
    private val cacheDir: String,
) : SiftRepository {
    private var libraryName: String = File(root).name
    private var revision: Long = 0
    private var libraryId: String = ""
    private var status: LibraryStatus = LibraryStatus.Ready
    private var fileCount: Long = 0
    private var scanState: String = "Not scanned yet"

    private var currentPlanJson: JSONObject? = null
    private var groupsCache: List<PlanGroupUi> = emptyList()
    private val itemsCache = mutableMapOf<String, List<PlanItemUi>>()
    private val archived = mutableSetOf<String>()
    private val undoOperations = mutableMapOf<String, String>()
    private var currentJobId: String? = null
    private var oneByOne = OneByOneOptionsUi()
    private var duplicatePlanId: String? = null
    private var duplicateGroupsCache: List<DuplicateGroupUi> = emptyList()

    companion object {
        fun chooseLibrary(root: String, cacheDir: String, timeZone: String): NativeSiftRepository {
            return try {
                open(root, cacheDir, init = false, timeZone = timeZone)
            } catch (error: BridgeException) {
                if (error.code == "not_found" && !File(root, "Sift").exists()) {
                    open(root, cacheDir, init = true, timeZone = timeZone)
                } else {
                    throw error
                }
            }
        }

        fun open(root: String, cacheDir: String, init: Boolean, timeZone: String): NativeSiftRepository {
            val payload = JSONObject()
                .put("root", root)
                .put("cache_dir", cacheDir)
                .put("name", File(root).name)
                .put("time_zone", timeZone)
            val result = SiftBridgeClient.open(if (init) "library.init" else "library.open", payload).getJSONObject("result")
            val repo = NativeSiftRepository(result.getLong("handle"), root, cacheDir)
            repo.readSummary(result)
            return repo
        }
    }

    private fun readSummary(result: JSONObject) {
        libraryId = result.optString("library_id", libraryId)
        libraryName = result.optString("name", libraryName)
        revision = result.optLong("revision", revision)
    }

    fun reconcileAndScan(onProgress: ((JobProgress) -> Unit)? = null): LibrarySummary {
        try {
            val result = SiftBridgeClient.call(handle, "library.reconcile").getJSONObject("result")
            readSummary(result)
            status = LibraryStatus.Ready
        } catch (error: BridgeException) {
            if (error.code == "catalog_busy") {
                status = LibraryStatus.Busy
            } else if (error.code == "permission") {
                status = LibraryStatus.AccessRevoked
            } else {
                throw error
            }
        }
        if (status == LibraryStatus.Ready) {
            scan(onProgress)
        }
        return library()
    }

    fun scan(onProgress: ((JobProgress) -> Unit)? = null): LibrarySummary {
        try {
            val jobId = SiftBridgeClient.startJob(handle, "library.scan", JSONObject())
            currentJobId = jobId
            val outcome = SiftBridgeClient.waitJob(handle, jobId, onProgress)
            currentJobId = null
            if (outcome.state == "failed") {
                val error = outcome.error
                if (error?.code == "catalog_busy") {
                    status = LibraryStatus.Busy
                    return library()
                }
                throw error ?: BridgeException("internal", "library.scan", "Scan failed")
            }
            val result = outcome.result ?: JSONObject()
            fileCount = result.optLong("files", fileCount)
            revision = result.optLong("revision", revision)
            scanState = "Scanned just now"
            status = LibraryStatus.Ready
        } catch (error: BridgeException) {
            if (error.code == "catalog_busy") {
                status = LibraryStatus.Busy
            } else if (error.code == "permission") {
                status = LibraryStatus.AccessRevoked
            } else {
                throw error
            }
        }
        return library()
    }

    override fun library(): LibrarySummary = LibrarySummary(
        name = libraryName,
        path = root,
        fileCountLabel = if (scanState == "Not scanned yet") "Scan on review" else "$fileCount files",
        scanState = scanState,
        status = status,
    )

    override fun presets(): List<DatePreset> = listOf(
        DatePreset(
            title = "Week of month",
            meaning = "Small folders for the first, second, and later weeks of each month.",
            destinationExample = "Sift/Dates/2026-12/week-2",
            default = true,
        ),
        DatePreset(
            title = "Month",
            meaning = "One folder for each month.",
            destinationExample = "Sift/Dates/2026-12",
        ),
        DatePreset(
            title = "Busy days",
            meaning = "Days with 3 or more files get their own folder. Busy days can get a name.",
            destinationExample = "Sift/Dates/SmartDays/2026/12-December/10-12-2026",
        ),
    )

    override fun libraryTools(): LibraryToolsSummary = LibraryToolsSummary(
        trashCount = 0,
        trashSizeBytes = 0,
        smartGroupsStatus = "Model not installed",
    )

    fun createPlan(presetTitle: String, onProgress: ((JobProgress) -> Unit)? = null): PlanSummaryUi {
        val payload = JSONObject()
        when (presetTitle) {
            "Week of month" -> payload.put("mode", "date.calendar").put("granularity", "week").put("layout", "flat")
            "Month" -> payload.put("mode", "date.calendar").put("granularity", "month").put("layout", "flat")
            "Busy days" -> payload.put("mode", "date.smart_days").put("layout", "flat")
            else -> payload.put("mode", "date.calendar").put("granularity", "week").put("layout", "flat")
        }
        return createPlanWithPayload(payload, onProgress)
    }

    override fun createPlan(request: ModeRequest): PlanSummaryUi {
        val payload = JSONObject()
        when (request.mode) {
            SortMode.Events -> {
                val options = request.options as? ModeOptions.Events ?: ModeOptions.Events()
                payload.put("mode", "events")
                    .put("gap_hours", options.gapHours)
                    .put("min_files", options.minFiles)
            }
            SortMode.Location -> payload.put("mode", "location")
            SortMode.Camera -> payload.put("mode", "camera")
            SortMode.TypeSource -> payload.put("mode", "type")
            SortMode.Extension -> payload.put("mode", "extension")
            SortMode.DateAllFiles -> {
                val options = request.options as? ModeOptions.DateAllFiles ?: ModeOptions.DateAllFiles()
                val smart = options.scheme == app.sift.android.ui.model.AnyFilesScheme.BusyDays
                payload.put("mode", if (smart) "any_files.date_smart_days" else "any_files.date_calendar")
                when (options.scheme) {
                    app.sift.android.ui.model.AnyFilesScheme.WeekOfMonth -> payload.put("granularity", "week")
                    app.sift.android.ui.model.AnyFilesScheme.Month -> payload.put("granularity", "month")
                    app.sift.android.ui.model.AnyFilesScheme.Year -> payload.put("granularity", "year")
                    app.sift.android.ui.model.AnyFilesScheme.BusyDays -> {}
                }
                payload.put("layout", "flat")
                payload.put(
                    "date_source",
                    if (options.fileTimeSource == app.sift.android.ui.model.FileTimeSource.Created) "created" else "modified",
                )
            }
        }
        return createPlanWithPayload(payload, null)
    }

    override fun busyDays(): List<BusyDayUi> {
        val result = SiftBridgeClient.call(handle, "busy_days.list", JSONObject()).getJSONObject("result")
        val raw = result.optJSONArray("days") ?: JSONArray()
        return buildList {
            for (i in 0 until raw.length()) {
                val day = raw.getJSONObject(i)
                add(
                    BusyDayUi(
                        date = day.optString("date"),
                        photoCount = day.optInt("photo_count"),
                        folderPreview = day.optString("folder_preview"),
                    ),
                )
            }
        }
    }

    override fun createBusyDaysPlan(dayNames: Map<String, String>): PlanSummaryUi {
        val names = JSONObject()
        for ((date, name) in dayNames) names.put(date, name)
        val payload = JSONObject()
            .put("mode", "date.smart_days")
            .put("layout", "flat")
            .put("day_names", names)
        return createPlanWithPayload(payload, null)
    }

    private fun createPlanWithPayload(payload: JSONObject, onProgress: ((JobProgress) -> Unit)?): PlanSummaryUi {
        val jobId = SiftBridgeClient.startJob(handle, "plan.create", payload)
        currentJobId = jobId
        val outcome = SiftBridgeClient.waitJob(handle, jobId, onProgress)
        currentJobId = null
        if (outcome.state != "succeeded" || outcome.result == null) {
            throw outcome.error ?: BridgeException("internal", "plan.create", "Plan creation failed")
        }
        val summary = outcome.result!!
        currentPlanJson = summary
        revision = summary.optLong("revision", revision)
        refreshGroups(summary.getString("plan_id"))
        return summary.toPlanSummary()
    }

    fun refreshPlan(presetTitle: String, onProgress: ((JobProgress) -> Unit)? = null): PlanSummaryUi =
        createPlan(presetTitle, onProgress)

    override fun plan(): PlanSummaryUi = currentPlanJson?.toPlanSummary()
        ?: PlanSummaryUi(
            id = "",
            title = "Review plan",
            subtitle = "No plan yet.",
            moveCount = 0,
            inPlaceCount = 0,
            skippedCount = 0,
            excludedCount = 0,
            blockedCount = 0,
            warnings = emptyList(),
            stale = false,
        )

    private fun refreshGroups(planId: String) {
        val all = mutableListOf<PlanGroupUi>()
        var cursor: Int? = 0
        while (cursor != null) {
            val result = SiftBridgeClient.call(
                handle,
                "plan.groups",
                JSONObject().put("plan_id", planId).put("cursor", cursor).put("limit", 500),
            ).getJSONObject("result")
            val groups = result.getJSONArray("groups")
            for (i in 0 until groups.length()) {
                val group = groups.getJSONObject(i)
                val count = group.optInt("item_count", 0)
                val size = group.optLong("size_bytes", 0)
                all.add(
                    PlanGroupUi(
                        id = group.getString("group_id"),
                        label = group.getString("label"),
                        destination = group.getString("destination"),
                        countLabel = "$count files · ${formatBytes(size)}",
                        hasAttention = group.optBoolean("has_attention", false),
                    ),
                )
            }
            cursor = if (result.isNull("next_cursor")) null else result.optInt("next_cursor")
        }
        groupsCache = all
        itemsCache.clear()
    }

    override fun planGroups(): List<PlanGroupUi> = groupsCache

    override fun planItems(groupId: String): List<PlanItemUi> {
        val planId = currentPlanJson?.optString("plan_id").orEmpty()
        if (planId.isEmpty()) return emptyList()
        val key = "$planId:$groupId"
        return itemsCache.getOrPut(key) {
            val result = SiftBridgeClient.call(
                handle,
                "plan.items",
                JSONObject().put("plan_id", planId).put("group_id", groupId).put("limit", 500),
            ).getJSONObject("result")
            result.getJSONArray("items").toPlanItems()
        }
    }

    override fun planCapabilities(): PlanCapabilities = PlanCapabilities(
        canRenameGroups = true,
        canSkipGroups = true,
        canMergeGroups = false,
        canSplitEvents = false,
        canNameDays = false,
    )

    override fun previewEdit(edit: PlanEdit): PlanSummaryUi {
        val planId = currentPlanJson?.optString("plan_id").orEmpty()
        val result = SiftBridgeClient.call(
            handle,
            "plan.preview.edit",
            JSONObject().put("plan_id", planId).put("edit", edit.toJson()),
        ).getJSONObject("result")
        return result.toPlanSummary()
    }

    override fun editPlan(edit: PlanEdit): PlanEditResult {
        return try {
            val planId = currentPlanJson?.optString("plan_id").orEmpty()
            val result = SiftBridgeClient.call(
                handle,
                "plan.edit",
                JSONObject().put("plan_id", planId).put("edit", edit.toJson()),
            ).getJSONObject("result")
            currentPlanJson = result
            revision = result.optLong("revision", revision)
            refreshGroups(result.getString("plan_id"))
            PlanEditResult(result.toPlanSummary(), message = "Plan updated")
        } catch (error: BridgeException) {
            PlanEditResult(plan(), error = error.message)
        }
    }

    fun applyPlan(planId: String, onProgress: ((JobProgress) -> Unit)? = null): ApplyResult {
        val jobId = SiftBridgeClient.startJob(handle, "plan.apply", JSONObject().put("plan_id", planId))
        currentJobId = jobId
        val outcome = SiftBridgeClient.waitJob(handle, jobId, onProgress)
        currentJobId = null
        if (outcome.state == "failed" || outcome.result == null) {
            val error = outcome.error
            if (error?.code == "source_changed" || error?.code == "conflict") {
                currentPlanJson = currentPlanJson?.put("stale", true)
            }
            throw error ?: BridgeException("internal", "plan.apply", "Apply failed")
        }
        val result = outcome.result!!
        val errors = result.optJSONArray("errors")
        val errorList = buildList {
            if (errors != null) for (i in 0 until errors.length()) add(errors.getString(i))
        }
        return ApplyResult(
            state = result.optString("state"),
            moved = result.optLong("moved") + result.optLong("copied") + result.optLong("linked") + result.optLong("removed"),
            skipped = result.optLong("skipped"),
            failed = result.optLong("failed"),
            operationId = result.optString("operation_id").takeIf { it.isNotEmpty() },
            errors = errorList,
        )
    }

    fun cancelJob() {
        val jobId = currentJobId ?: return
        runCatching { SiftBridgeClient.cancelJob(handle, jobId) }
    }

    override fun history(filter: HistoryFilter): List<HistoryOperationUi> {
        val result = SiftBridgeClient.call(handle, "history.list", JSONObject().put("limit", 500)).getJSONObject("result")
        val operations = result.getJSONArray("operations")
        val mapped = buildList {
            for (i in 0 until operations.length()) {
                val op = operations.getJSONObject(i)
                val opId = op.getString("op_id")
                if (opId in archived) continue
                add(op.toHistoryOperation(libraryName))
            }
        }
        return when (filter) {
            HistoryFilter.All -> mapped
            HistoryFilter.NeedsAttention -> mapped.filter { it.needsAttention }
            HistoryFilter.Undone -> mapped.filter { it.status == OperationStatus.Undone }
        }
    }

    override fun operation(id: String): OperationDetailUi? {
        return try {
            val result = SiftBridgeClient.call(
                handle,
                "history.detail",
                JSONObject().put("operation_id", id).put("limit", 500),
            ).getJSONObject("result")
            val operation = result.getJSONObject("operation").toHistoryOperation(libraryName)
            val rawItems = result.getJSONArray("items")
            val items = rawItems.toPlanItems()
            val errors = buildList {
                for (i in 0 until rawItems.length()) {
                    val item = rawItems.getJSONObject(i)
                    val status = item.optString("status")
                    val error = item.optString("error")
                    if (status == "failed" || error.isNotEmpty()) {
                        add(OperationErrorUi("operation_failed", error.ifEmpty { "This file needs attention." }))
                    }
                }
            }
            OperationDetailUi(
                operation = operation,
                planType = if (operation.type == "Undo") "Undo" else "Date sort",
                items = items,
                errors = errors,
                canUndo = operation.status in setOf(
                    OperationStatus.Done,
                    OperationStatus.Stopped,
                    OperationStatus.Failed,
                ),
                canRedo = false,
            )
        } catch (_: BridgeException) {
            null
        }
    }

    override fun archiveOperation(id: String) {
        archived.add(id)
    }

    override fun undoPlan(key: String): UndoPlanUi {
        return try {
            val result = SiftBridgeClient.call(
                handle,
                "undo.prepare",
                JSONObject().put("operation_id", key),
            ).getJSONObject("result")
            val plan = result.getJSONObject("plan")
            val planId = plan.getString("plan_id")
            undoOperations[planId] = key
            val itemsJson = SiftBridgeClient.call(
                handle,
                "plan.items",
                JSONObject().put("plan_id", planId).put("limit", 500),
            ).getJSONObject("result").getJSONArray("items")
            val items = itemsJson.toPlanItems()
            val conflicts = buildList {
                for (i in 0 until itemsJson.length()) {
                    val raw = itemsJson.getJSONObject(i)
                    if (raw.optString("action") == "blocked") {
                        val source = raw.optString("source")
                        val dest = raw.optString("destination")
                        add(
                            UndoConflictUi(
                                id = raw.optString("item_id"),
                                itemName = source.substringAfterLast('/'),
                                originalFolder = dest.substringBeforeLast('/', ""),
                                newName = "",
                            ),
                        )
                    }
                }
            }
            val moves = plan.optInt("moves")
            UndoPlanUi(
                key = planId,
                title = "Undo this date sort?",
                summary = "$moves files will move back to their original folders.",
                moveCount = moves,
                applyLabel = "Apply undo plan · $moves files",
                conflicts = conflicts,
                blockers = emptyList(),
                items = items,
            )
        } catch (error: BridgeException) {
            UndoPlanUi(
                key = "",
                title = "Undo needs attention",
                summary = error.message,
                moveCount = 0,
                applyLabel = "Apply undo plan · 0 files",
                blockers = listOf(UndoBlockerUi("", "Undo is blocked.", error.message)),
            )
        }
    }

    override fun applyUndoPlan(plan: UndoPlanUi): String {
        val operationId = undoOperations[plan.key] ?: error("Missing undo operation")
        if (operationId.isEmpty()) {
            val jobId = SiftBridgeClient.startJob(handle, "plan.apply", JSONObject().put("plan_id", plan.key))
            currentJobId = jobId
            val outcome = SiftBridgeClient.waitJob(handle, jobId)
            currentJobId = null
            if (outcome.state == "failed" || outcome.result == null) {
                return "Restore needs attention: ${outcome.error?.message ?: "the operation failed"}"
            }
            return "Restored files from Trash."
        }
        val jobId = SiftBridgeClient.startJob(
            handle,
            "undo.apply",
            JSONObject().put("plan_id", plan.key).put("operation_id", operationId),
        )
        currentJobId = jobId
        val outcome = SiftBridgeClient.waitJob(handle, jobId)
        currentJobId = null
        if (outcome.state == "failed" || outcome.result == null) {
            val error = outcome.error
            return "Undo needs attention: ${error?.message ?: "the operation failed"}"
        }
        val result = outcome.result!!
        val apply = result.optJSONObject("apply") ?: JSONObject()
        val moved = apply.optLong("moved")
        return if (result.optBoolean("all_restored", false)) {
            "Undid this sort. $moved files went back."
        } else {
            "Undid $moved files. Some files need attention."
        }
    }

    override fun trash(): List<TrashItemUi> = trashPage().items

    override fun trashPage(offset: Int, limit: Int): TrashPageUi {
        val result = SiftBridgeClient.call(handle, "trash.list", JSONObject()).getJSONObject("result")
        val raw = result.optJSONArray("items") ?: JSONArray()
        val all = buildList {
            for (i in 0 until raw.length()) {
                val item = raw.getJSONObject(i)
                add(
                    TrashItemUi(
                        id = item.optString("trash_id"),
                        name = item.optString("original_name"),
                        originalPath = item.optString("source"),
                        sizeBytes = item.optLong("size"),
                        dateLabel = item.optString("cleaned_at").take(10),
                    ),
                )
            }
        }
        val page = all.drop(offset).take(limit)
        return TrashPageUi(
            items = page,
            totalCount = all.size,
            totalBytes = all.sumOf { it.sizeBytes },
            nextOffset = (offset + page.size).takeIf { it < all.size },
        )
    }

    override fun trashEmptyPreview(ids: Set<String>?): TrashEmptyPreviewUi {
        val payload = JSONObject()
        if (ids != null) payload.put("ids", JSONArray(ids.toList()))
        val result = SiftBridgeClient.call(handle, "trash.preview", payload).getJSONObject("result")
        return TrashEmptyPreviewUi(result.optInt("items"), result.optLong("bytes"))
    }

    override fun emptyTrash(ids: Set<String>): Int {
        val payload = JSONObject().put("ids", JSONArray(ids.toList()))
        val result = SiftBridgeClient.call(handle, "trash.empty", payload).getJSONObject("result")
        return result.optInt("deleted")
    }

    override fun emptyAllTrash(): Int {
        val result = SiftBridgeClient.call(handle, "trash.empty", JSONObject().put("ids", JSONObject.NULL)).getJSONObject("result")
        return result.optInt("deleted")
    }

    override fun trashRestorePlan(ids: Set<String>): UndoPlanUi {
        val payload = JSONObject().put("ids", JSONArray(ids.toList()))
        val result = SiftBridgeClient.call(handle, "trash.restore.plan", payload).getJSONObject("result")
        val planId = result.optString("plan_id")
        undoOperations[planId] = ""
        return UndoPlanUi(
            key = planId,
            title = "Restore from Trash?",
            summary = "${ids.size} ${if (ids.size == 1) "item" else "items"} will return to their original folders.",
            moveCount = result.optInt("moves"),
            applyLabel = "Apply restore plan · ${result.optInt("moves")} files",
        )
    }

    override fun duplicatePlan(): DuplicatePlanUi? {
        val id = duplicatePlanId ?: return null
        return duplicateSummary(id)
    }

    override fun planDuplicates(): DuplicatePlanUi {
        val payload = JSONObject().put(
            "kinds",
            JSONArray(listOf("exact", "creation", "resized", "similar", "video")),
        )
        val result = SiftBridgeClient.call(handle, "duplicate.plan", payload).getJSONObject("result")
        val id = result.optString("plan_id")
        duplicatePlanId = id
        refreshDuplicateGroups(id)
        return duplicateSummary(id)
    }

    private fun duplicateSummary(planId: String): DuplicatePlanUi {
        val exact = duplicateGroupsCache.count { it.kind == DuplicateKind.Exact }
        val needs = duplicateGroupsCache.count { it.note == "review_only" }
        val remove = duplicateGroupsCache.sumOf { it.removeCount }
        return DuplicatePlanUi(
            planId = planId,
            exactGroups = exact,
            needsReviewGroups = needs,
            removeCount = remove,
        )
    }

    private fun refreshDuplicateGroups(planId: String) {
        val result = SiftBridgeClient.call(handle, "duplicate.groups", JSONObject().put("plan_id", planId)).getJSONObject("result")
        duplicateGroupsCache = parseDuplicateGroups(result.optJSONArray("groups") ?: JSONArray())
    }

    private fun parseDuplicateGroups(raw: JSONArray): List<DuplicateGroupUi> {
        val out = mutableListOf<DuplicateGroupUi>()
        for (i in 0 until raw.length()) {
            val group = raw.getJSONObject(i)
            val keeperRaw = group.getJSONObject("keeper")
            val kind = when (group.optString("kind")) {
                "exact" -> DuplicateKind.Exact
                "creation" -> DuplicateKind.Creation
                "resized" -> DuplicateKind.Resized
                "similar" -> DuplicateKind.Similar
                else -> DuplicateKind.Video
            }
            val keeper = DuplicateCopyUi(
                id = keeperRaw.optString("path"),
                name = keeperRaw.optString("path").substringAfterLast('/'),
                path = keeperRaw.optString("path"),
                sizeBytes = keeperRaw.optLong("size"),
                state = ReviewState.Keep,
                effective = ReviewState.Keep,
                isKeeper = true,
            )
            val copiesRaw = group.optJSONArray("copies") ?: JSONArray()
            val copies = buildList {
                for (j in 0 until copiesRaw.length()) {
                    val copy = copiesRaw.getJSONObject(j)
                    add(
                        DuplicateCopyUi(
                            id = copy.optString("path"),
                            name = copy.optString("path").substringAfterLast('/'),
                            path = copy.optString("path"),
                            sizeBytes = copy.optLong("size"),
                            state = parseReviewState(copy.optString("state")),
                            effective = parseReviewState(copy.optString("effective")),
                            effectiveNote = copy.optString("effective").takeIf { it.isNotEmpty() },
                        ),
                    )
                }
            }
            val reviewOnly = group.optBoolean("review_only")
            out.add(
                DuplicateGroupUi(
                    id = group.optString("group_id"),
                    kind = kind,
                    keeper = keeper,
                    copies = copies,
                    copyCount = copies.size,
                    loadedCount = copies.size,
                    keepCount = copies.count { it.effective == ReviewState.Keep },
                    removeCount = copies.count { it.effective == ReviewState.Remove },
                    note = if (reviewOnly) "review_only" else null,
                ),
            )
        }
        return out
    }

    private fun parseReviewState(value: String): ReviewState = when (value) {
        "keep" -> ReviewState.Keep
        "remove" -> ReviewState.Remove
        else -> ReviewState.Undecided
    }

    override fun duplicateGroups(filter: DuplicateFilter): List<DuplicateGroupUi> = when (filter) {
        DuplicateFilter.ExactCopies -> duplicateGroupsCache.filter { it.kind == DuplicateKind.Exact }
        DuplicateFilter.NeedsReview -> duplicateGroupsCache.filter { it.note == "review_only" }
    }

    override fun loadMoreDuplicateCopies(groupId: String) {}

    private fun setDecision(paths: List<String>, state: ReviewState) {
        val planId = duplicatePlanId ?: return
        val updates = JSONArray()
        for (path in paths) {
            updates.put(JSONObject().put("path", path).put("state", state.name.lowercase()))
        }
        val result = SiftBridgeClient.call(
            handle,
            "duplicate.decide",
            JSONObject().put("plan_id", planId).put("updates", updates),
        ).getJSONObject("result")
        duplicateGroupsCache = parseDuplicateGroups(result.optJSONArray("groups") ?: JSONArray())
    }

    override fun decideDuplicate(groupId: String, copyId: String, state: ReviewState) {
        setDecision(listOf(copyId), state)
    }

    override fun keepAllDuplicates(groupId: String) {
        val group = duplicateGroupsCache.firstOrNull { it.id == groupId } ?: return
        setDecision(group.copies.map { it.path }, ReviewState.Keep)
    }

    override fun removeAllExactDuplicates(groupId: String) {
        val group = duplicateGroupsCache.firstOrNull { it.id == groupId } ?: return
        if (group.kind != DuplicateKind.Exact) return
        setDecision(group.copies.map { it.path }, ReviewState.Remove)
    }

    override fun createCleanPlan(): PlanSummaryUi {
        val planId = duplicatePlanId ?: error("No duplicate plan")
        val result = SiftBridgeClient.call(
            handle,
            "duplicate.clean.create",
            JSONObject().put("plan_id", planId),
        ).getJSONObject("result")
        currentPlanJson = result
        refreshGroups(result.optString("plan_id"))
        return result.toPlanSummary()
    }

    override fun semanticIndex(): String {
        val result = SiftBridgeClient.call(handle, "semantic.index", JSONObject()).getJSONObject("result")
        val indexed = result.optInt("indexed")
        val total = result.optInt("total_images")
        val failed = result.optInt("failed")
        return "Indexed $indexed of $total images${if (failed > 0) " · $failed failed" else ""}."
    }

    override fun semanticGroups(): List<SmartGroupUi> {
        val result = SiftBridgeClient.call(handle, "semantic.groups", JSONObject()).getJSONObject("result")
        val raw = result.optJSONArray("groups") ?: JSONArray()
        return buildList {
            for (i in 0 until raw.length()) {
                val group = raw.getJSONObject(i)
                val members = group.optJSONArray("members") ?: JSONArray()
                val paths = buildList {
                    for (j in 0 until members.length()) {
                        add(members.getJSONObject(j).optString("path"))
                    }
                }
                add(SmartGroupUi(group.optString("id"), group.optString("label"), paths))
            }
        }
    }

    override fun materializeGroup(group: SmartGroupUi, copy: Boolean): PlanSummaryUi {
        val payload = JSONObject()
            .put("kind", "groups")
            .put("view_id", group.id)
            .put("label", group.label)
            .put("sources", JSONArray(group.paths))
            .put("copy", copy)
        val result = SiftBridgeClient.call(handle, "semantic.materialize", payload).getJSONObject("result")
        currentPlanJson = result
        refreshGroups(result.optString("plan_id"))
        return result.toPlanSummary()
    }

    override fun applyCleanPlan(): CleanResultUi {
        val planId = currentPlanJson?.optString("plan_id").orEmpty()
        val jobId = SiftBridgeClient.startJob(handle, "plan.apply", JSONObject().put("plan_id", planId))
        currentJobId = jobId
        val outcome = SiftBridgeClient.waitJob(handle, jobId)
        currentJobId = null
        if (outcome.state == "failed" || outcome.result == null) {
            throw outcome.error ?: BridgeException("internal", "plan.apply", "Clean failed")
        }
        val result = outcome.result!!
        val trash = trashPage()
        return CleanResultUi(
            operationId = result.optString("operation_id"),
            copiesMoved = result.optInt("moved"),
            trashCount = trash.totalCount,
        )
    }

    override fun oneByOne(): OneByOneOptionsUi {
        val result = SiftBridgeClient.call(handle, "one_by_one.options", JSONObject()).getJSONObject("result")
        val slotsRaw = result.optJSONArray("slots") ?: JSONArray()
        val slots = buildList {
            for (i in 0 until slotsRaw.length()) {
                val slot = slotsRaw.getJSONObject(i)
                add(
                    OneByOneSlotUi(
                        name = slot.optString("name"),
                        path = slot.optString("path"),
                        external = slot.optBoolean("external"),
                    ),
                )
            }
        }
        oneByOne = OneByOneOptionsUi(
            includeSorted = result.optBoolean("include_sorted"),
            defaultQueueCount = result.optInt("default_queue_count"),
            sortedQueueCount = result.optInt("sorted_queue_count"),
            slots = slots,
            maxSlots = result.optInt("max_slots", 10),
        )
        return oneByOne
    }

    override fun setIncludeSorted(enabled: Boolean): OneByOneOptionsUi {
        SiftBridgeClient.call(
            handle,
            "one_by_one.set_include_sorted",
            JSONObject().put("enabled", enabled),
        )
        return oneByOne()
    }

    override fun addOneByOneSlot(name: String, path: String): OneByOneEditResult {
        return try {
            SiftBridgeClient.call(
                handle,
                "one_by_one.add_slot",
                JSONObject().put("name", name).put("path", path),
            )
            OneByOneEditResult(options = oneByOne())
        } catch (error: BridgeException) {
            OneByOneEditResult(error = error.message)
        }
    }

    override fun removeOneByOneSlot(name: String): OneByOneOptionsUi {
        SiftBridgeClient.call(
            handle,
            "one_by_one.remove_slot",
            JSONObject().put("name", name),
        )
        return oneByOne()
    }

    override fun oneByOneSession(): OneByOneSessionUi = oneByOneAction("one_by_one.session")

    private fun oneByOneAction(op: String, payload: JSONObject = JSONObject()): OneByOneSessionUi {
        val result = SiftBridgeClient.call(handle, op, payload).getJSONObject("result")
        return result.toOneByOneSession()
    }

    override fun startOneByOne(): OneByOneSessionUi = oneByOneAction("one_by_one.start")
    override fun oneByOneMove(slotName: String): OneByOneSessionUi =
        oneByOneAction("one_by_one.move", JSONObject().put("slot", slotName))
    override fun oneByOneNotNeeded(): OneByOneSessionUi = oneByOneAction("one_by_one.not_needed")
    override fun oneByOneSkip(): OneByOneSessionUi = oneByOneAction("one_by_one.skip")
    override fun oneByOnePrevious(): OneByOneSessionUi = oneByOneAction("one_by_one.previous")
    override fun oneByOneUndoLast(): OneByOneSessionUi = oneByOneAction("one_by_one.undo_last")
    override fun finishOneByOne(): OneByOneSessionUi = oneByOneAction("one_by_one.finish")

    fun close() {
        runCatching { SiftBridgeClient.close(handle) }
    }
}

private fun JSONObject.toPlanSummary(): PlanSummaryUi {
    val moves = optInt("moves")
    val groups = optInt("groups")
    val items = optInt("items")
    val warnings = buildList {
        val raw = optJSONArray("warnings")
        if (raw != null) for (i in 0 until raw.length()) add(raw.getString(i))
    }
    val copies = optInt("copies")
    val linked = optInt("linked")
    val materialize = copies + linked > 0
    val totalWork = moves + copies + linked
    return PlanSummaryUi(
        id = optString("plan_id"),
        title = if (materialize) "Review materialization plan" else "Review plan",
        subtitle = if (materialize) "$copies copies and $linked links will be created." else if (moves == 0) "Nothing to move." else "$moves files will move into $groups folders.",
        moveCount = totalWork,
        itemNoun = if (materialize) "copies" else "files",
        applyActionLabel = if (materialize) "Apply $totalWork copies" else null,
        inPlaceCount = optInt("in_place"),
        skippedCount = optInt("skips"),
        excludedCount = optInt("excluded"),
        blockedCount = optInt("blocked"),
        warnings = warnings,
        stale = optBoolean("stale", false),
        createdLabel = optString("created_at", "").takeIf { it.isNotEmpty() } ?: "Created just now",
        libraryName = optString("library_name", "Library"),
        kind = when (optString("kind")) {
            "clean" -> app.sift.android.ui.model.PlanKindUi.Clean
            "undo" -> app.sift.android.ui.model.PlanKindUi.Undo
            else -> app.sift.android.ui.model.PlanKindUi.Sort
        },
    )
}

private fun JSONArray.toPlanItems(): List<PlanItemUi> {
    val out = mutableListOf<PlanItemUi>()
    for (i in 0 until length()) {
        val item = getJSONObject(i)
        val source = item.optString("source")
        val destination = item.optString("destination")
        val captureDate = if (item.isNull("capture_date")) "No date found" else item.optString("capture_date")
        val captureSource = if (item.isNull("capture_source")) "" else item.optString("capture_source")
        val capture = if (captureSource.isEmpty()) captureDate else "$captureDate · ${captureSource.uppercase()}"
        out.add(
            PlanItemUi(
                id = item.optString("item_id", item.optString("id")),
                name = source.substringAfterLast('/'),
                currentFolder = source.substringBeforeLast('/', ""),
                newFolder = destination.substringBeforeLast('/', ""),
                capture = capture,
                action = when (item.optString("action")) {
                    "skip" -> PlanAction.Skip
                    "exclude" -> PlanAction.Exclude
                    "in_place" -> PlanAction.InPlace
                    "blocked" -> PlanAction.Blocked
                    else -> PlanAction.Move
                },
            ),
        )
    }
    return out
}

private fun JSONObject.toHistoryOperation(libraryName: String): HistoryOperationUi {
    val opId = getString("op_id")
    val kind = optString("kind")
    val mode = if (isNull("mode")) null else optString("mode")
    val state = optString("state")
    val counts = optJSONObject("counts") ?: JSONObject()
    val moved = counts.optLong("moved", 0)
    val status = when (state) {
        "applied" -> OperationStatus.Done
        "undone" -> OperationStatus.Undone
        "partially_undone", "partial" -> OperationStatus.PartiallyUndone
        "stopped" -> OperationStatus.Stopped
        "applying" -> OperationStatus.Interrupted
        else -> OperationStatus.Failed
    }
    val type = when {
        kind == "undo" -> "Undo"
        kind == "clean" -> "Clean duplicates"
        mode == "date.smart_days" -> "Busy days"
        else -> "Date sort"
    }
    return HistoryOperationUi(
        id = opId,
        type = type,
        countLabel = "$moved files",
        timeLabel = optString("started").take(16).replace('T', ' '),
        status = status,
        libraryName = libraryName,
        needsAttention = status in setOf(
            OperationStatus.Stopped,
            OperationStatus.Interrupted,
            OperationStatus.Failed,
            OperationStatus.PartiallyUndone,
        ),
    )
}

private fun PlanEdit.toJson(): JSONObject {
    return when (this) {
        is PlanEdit.Exclude -> JSONObject().put("exclude", JSONArray().put(itemId))
        is PlanEdit.Include -> JSONObject().put("include", JSONArray().put(itemId))
        is PlanEdit.RenameGroup -> JSONObject().put("rename_groups", JSONArray().put(JSONArray().put(groupId).put(name)))
        is PlanEdit.SkipGroup -> JSONObject().put("skip_groups", JSONArray().put(groupId))
        is PlanEdit.MergeGroups -> JSONObject().put("merge_groups", JSONArray())
        is PlanEdit.SplitGroup -> JSONObject()
        is PlanEdit.DayName -> JSONObject()
    }
}

private fun formatBytes(bytes: Long): String {
    val mb = bytes / 1_000_000.0
    return if (mb >= 1.0) String.format(Locale.US, "%.1f MB", mb) else "$bytes bytes"
}

private fun JSONObject.toOneByOneSession(): OneByOneSessionUi {
    val current = optJSONObject("current")?.let { item ->
        OneByOneQueueItemUi(
            id = item.optString("id"),
            name = item.optString("name"),
            path = item.optString("path"),
            previewKind = if (item.optString("preview_kind") == "video") QueuePreviewKind.Video else QueuePreviewKind.Photo,
        )
    }
    return OneByOneSessionUi(
        active = optBoolean("active"),
        current = current,
        position = optInt("position"),
        total = optInt("total"),
        movedCount = optInt("moved_count"),
        canUndoLast = optBoolean("can_undo_last"),
        finished = optBoolean("finished"),
        message = if (isNull("message")) null else optString("message"),
    )
}
