package app.sift.android.data

import app.sift.android.ui.model.ArchivedDeletePreviewUi
import app.sift.android.ui.model.DatePreset
import app.sift.android.ui.model.HistoryFilter
import app.sift.android.ui.model.HistoryOperationUi
import app.sift.android.ui.model.HistoryPageUi
import app.sift.android.ui.model.DuplicateGroupsPageUi
import app.sift.android.ui.model.EmptyDirsUi
import app.sift.android.ui.model.LibraryStatus
import app.sift.android.ui.model.LibrarySummary
import app.sift.android.ui.model.CleanResultUi
import app.sift.android.ui.model.DuplicateCopyUi
import app.sift.android.ui.model.DuplicateGroupUi
import app.sift.android.ui.model.DuplicatePlanUi
import app.sift.android.ui.model.DuplicateSummaryUi
import app.sift.android.ui.model.ReviewState
import app.sift.android.ui.model.TrashEmptyPreviewUi
import app.sift.android.ui.model.TrashPageUi
import app.sift.android.ui.model.OperationDetailUi
import app.sift.android.ui.model.OperationErrorUi
import app.sift.android.ui.model.OperationStatus
import app.sift.android.ui.model.PlanAction
import app.sift.android.ui.model.PlanCapabilities
import app.sift.android.ui.model.PlanEdit
import app.sift.android.ui.model.PlanEditResult
import app.sift.android.ui.model.PlanGroupUi
import app.sift.android.ui.model.PlanItemUi
import app.sift.android.ui.model.PlanItemsPageUi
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
    val duplicates: Long = 0,
    val removedDirs: Long = 0,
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
    private val archived: MutableSet<String> by lazy { loadArchived() }
    private val deletedOperations: MutableSet<String> by lazy { loadDeletedOperations() }
    private val undoOperations = mutableMapOf<String, String>()
    @Volatile
    private var currentJobId: String? = null
    private var duplicatePlanId: String? = null
    private var duplicateGroupsCache: List<DuplicateGroupUi> = emptyList()
    private var duplicateGroupsNextCursor: Int? = 0
    private var duplicateGroupsTotal: Int = 0
    private val duplicateCopiesNextCursor = mutableMapOf<String, Int?>()

    companion object {
        fun chooseLibrary(
            root: String,
            cacheDir: String,
            timeZone: String,
        ): NativeSiftRepository {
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

        fun open(
            root: String,
            cacheDir: String,
            init: Boolean,
            timeZone: String,
        ): NativeSiftRepository {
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

    fun reconcileOnly(): LibrarySummary {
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
        return library()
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
            if (outcome.state == "stopped") {
                scanState = "Scan stopped"
                status = LibraryStatus.Ready
                return library()
            }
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
            } else if (error.code == "cancelled") {
                scanState = "Scan stopped"
                status = LibraryStatus.Ready
            } else {
                throw error
            }
        }
        return library()
    }

    val scannedFileCount: Long get() = fileCount
    val rootPath: String get() = root

    fun seedScanSummary(count: Long, label: String) {
        fileCount = count
        scanState = label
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
            destinationExample = "2026/12-December/week-2",
            default = true,
        ),
        DatePreset(
            title = "Month",
            meaning = "One folder for each month.",
            destinationExample = "2026/12-December",
        ),
        DatePreset(
            title = "Year",
            meaning = "One folder for each year.",
            destinationExample = "2026",
        ),
    )

    override fun createSorterPlan(rule: String, includeAllFiles: Boolean): PlanSummaryUi {
        val payload = JSONObject()
        val granularity = if (rule == "month" || rule == "year") rule else "week"
        payload.put("mode", if (includeAllFiles) "any_files.date_calendar" else "date.calendar")
        payload.put("granularity", granularity)
        payload.put("layout", "flat")
        if (includeAllFiles) payload.put("date_source", "modified")
        payload.put("include_exact_duplicates", true)
        return createPlanWithPayload(payload, null)
    }

    private fun createPlanWithPayload(payload: JSONObject, onProgress: ((JobProgress) -> Unit)?): PlanSummaryUi {
        val jobId = SiftBridgeClient.startJob(handle, "plan.create", payload)
        currentJobId = jobId
        val outcome = SiftBridgeClient.waitJob(handle, jobId, onProgress)
        currentJobId = null
        if (outcome.state == "stopped") {
            throw BridgeException("cancelled", "plan.create", "Stopped")
        }
        if (outcome.state != "succeeded" || outcome.result == null) {
            throw outcome.error ?: BridgeException("internal", "plan.create", "Plan creation failed")
        }
        val summary = outcome.result!!
        currentPlanJson = summary
        revision = summary.optLong("revision", revision)
        refreshGroups(summary.getString("plan_id"))
        return summary.toPlanSummary()
    }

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
                        itemCount = count,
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

    override fun planItemsPage(groupId: String, cursor: Int, limit: Int): PlanItemsPageUi {
        val planId = currentPlanJson?.optString("plan_id").orEmpty()
        if (planId.isEmpty()) return PlanItemsPageUi(emptyList(), 0, null)
        val result = SiftBridgeClient.call(
            handle,
            "plan.items",
            JSONObject()
                .put("plan_id", planId)
                .put("group_id", groupId)
                .put("cursor", cursor)
                .put("limit", limit),
        ).getJSONObject("result")
        return PlanItemsPageUi(
            items = result.getJSONArray("items").toPlanItems(),
            total = result.optInt("total", 0),
            nextCursor = if (result.isNull("next_cursor")) null else result.optInt("next_cursor"),
        )
    }

    override fun planItems(groupId: String): List<PlanItemUi> {
        val planId = currentPlanJson?.optString("plan_id").orEmpty()
        if (planId.isEmpty()) return emptyList()
        val key = "$planId:$groupId"
        return itemsCache.getOrPut(key) {
            val all = mutableListOf<PlanItemUi>()
            var cursor: Int? = 0
            while (cursor != null) {
                val result = SiftBridgeClient.call(
                    handle,
                    "plan.items",
                    JSONObject()
                        .put("plan_id", planId)
                        .put("group_id", groupId)
                        .put("cursor", cursor)
                        .put("limit", 500),
                ).getJSONObject("result")
                all.addAll(result.getJSONArray("items").toPlanItems())
                cursor = if (result.isNull("next_cursor")) null else result.optInt("next_cursor")
            }
            all
        }
    }

    override fun planCapabilities(): PlanCapabilities {
        return PlanCapabilities(
            canRenameGroups = true,
            canSkipGroups = true,
            canToggleDuplicates = currentPlanJson?.optJSONObject("duplicates") != null,
        )
    }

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
            duplicates = result.optLong("duplicates"),
            removedDirs = result.optLong("removed_dirs"),
        )
    }

    fun cancelJob() {
        val jobId = currentJobId ?: return
        runCatching { SiftBridgeClient.cancelJob(handle, jobId) }
    }

    fun activeJobId(): String? = currentJobId

    override fun history(filter: HistoryFilter): List<HistoryOperationUi> {
        val all = mutableListOf<HistoryOperationUi>()
        var cursor: Int? = 0
        while (cursor != null) {
            val page = historyPage(filter, cursor, 100)
            all.addAll(page.operations)
            cursor = page.nextCursor
        }
        return all
    }

    override fun historyPage(filter: HistoryFilter, cursor: Int, limit: Int): HistoryPageUi {
        val collected = mutableListOf<HistoryOperationUi>()
        var nextCursor: Int? = cursor
        var total = 0
        var guard = 0
        while (nextCursor != null && collected.size < limit && guard < 20) {
            guard++
            val result = SiftBridgeClient.call(
                handle,
                "history.list",
                JSONObject().put("cursor", nextCursor).put("limit", maxOf(limit, 50)),
            ).getJSONObject("result")
            total = result.optInt("total", total)
            val operations = result.getJSONArray("operations")
            for (i in 0 until operations.length()) {
                val op = operations.getJSONObject(i)
                val opId = op.getString("op_id")
                if (opId in deletedOperations) continue
                val mapped = op.toHistoryOperation(libraryName).copy(archived = opId in archived)
                val keep = when (filter) {
                    HistoryFilter.All -> !mapped.archived
                    HistoryFilter.NeedsAttention -> !mapped.archived && mapped.needsAttention
                    HistoryFilter.Undone -> !mapped.archived && mapped.status == OperationStatus.Undone
                    HistoryFilter.Archived -> mapped.archived
                }
                if (keep && collected.size < limit) collected.add(mapped)
            }
            nextCursor = if (result.isNull("next_cursor")) null else result.optInt("next_cursor")
        }
        return HistoryPageUi(collected, total, nextCursor)
    }

    override fun operation(id: String): OperationDetailUi? {
        if (id in deletedOperations) return null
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
                planType = operation.type,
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
        saveArchived()
    }

    override fun unarchiveOperation(id: String) {
        archived.remove(id)
        saveArchived()
    }

    override fun archivedDeletePreview(id: String): ArchivedDeletePreviewUi {
        val detail = operation(id) ?: error("History operation not found")
        val planId = operationPlanId(detail.operation)
        val linked = linkedTrashItems(detail.operation, planId)
        return ArchivedDeletePreviewUi(
            operationId = id,
            title = detail.operation.type,
            trashCount = linked.size,
            trashBytes = linked.sumOf { it.sizeBytes },
        )
    }

    override fun deleteArchivedOperation(id: String): ArchivedDeletePreviewUi {
        val preview = archivedDeletePreview(id)
        if (preview.trashCount > 0) {
            val detail = operation(id) ?: error("History operation not found")
            val planId = operationPlanId(detail.operation)
            val ids = linkedTrashItems(detail.operation, planId).map { it.id }.toSet()
            if (ids.size != preview.trashCount) error("Linked trash changed, try again")
            val deleted = emptyTrash(ids)
            if (deleted != ids.size) error("Some trash items could not be deleted, try again")
        }
        archived.remove(id)
        saveArchived()
        deletedOperations.add(id)
        saveDeletedOperations()
        return preview
    }

    private fun operationPlanId(operation: HistoryOperationUi): String {
        return try {
            val result = SiftBridgeClient.call(
                handle,
                "history.detail",
                JSONObject().put("operation_id", operation.id).put("limit", 1),
            ).getJSONObject("result")
            result.getJSONObject("operation").optString("plan_id")
        } catch (_: Throwable) {
            ""
        }
    }

    private fun linkedTrashItems(operation: HistoryOperationUi, planId: String): List<TrashItemUi> {
        return trashPage(0, 100_000).items.filter { item ->
            (planId.isNotEmpty() && item.cleanPlanId == planId) || item.operationId == operation.id
        }
    }

    private fun deletedOperationsFile(): File = File(root, ".sift/deleted-operations.json")

    private fun loadDeletedOperations(): MutableSet<String> {
        val file = deletedOperationsFile()
        if (!file.isFile) return mutableSetOf()
        return runCatching {
            val array = JSONArray(file.readText())
            buildSet { for (i in 0 until array.length()) add(array.getString(i)) }.toMutableSet()
        }.getOrDefault(mutableSetOf())
    }

    private fun saveDeletedOperations() {
        runCatching {
            val file = deletedOperationsFile()
            file.parentFile?.mkdirs()
            file.writeText(JSONArray(deletedOperations.sorted()).toString())
        }
    }

    private fun archivedFile(): File = File(root, ".sift/archived-operations.json")

    private fun loadArchived(): MutableSet<String> {
        val file = archivedFile()
        if (!file.isFile) return mutableSetOf()
        return runCatching {
            val array = JSONArray(file.readText())
            buildSet { for (i in 0 until array.length()) add(array.getString(i)) }.toMutableSet()
        }.getOrDefault(mutableSetOf())
    }

    private fun saveArchived() {
        runCatching {
            val file = archivedFile()
            file.parentFile?.mkdirs()
            val array = JSONArray(archived.sorted())
            file.writeText(array.toString())
        }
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
            val moved = plan.optInt("moves") + plan.optInt("restored")
            val removals = plan.optInt("removals")
            val total = moved + removals
            UndoPlanUi(
                key = planId,
                title = "Undo this operation?",
                summary = when {
                    removals > 0 && moved == 0 -> "$removals copies will be removed."
                    moved > 0 && removals > 0 -> "$moved files will return and $removals copies will be removed."
                    else -> "$moved files will return to their previous state."
                },
                moveCount = total,
                applyLabel = if (removals > 0 && moved == 0) {
                    "Remove $removals copies"
                } else {
                    "Apply undo · $moved files"
                },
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
        val removed = apply.optLong("removed")
        val removedDirs = apply.optLong("removed_dirs")
        val dirs = if (removedDirs > 0) " Removed $removedDirs empty folders." else ""
        return if (result.optBoolean("all_restored", false)) {
            when {
                moved > 0 -> "Undid this sort. $moved files went back.$dirs"
                removed > 0 -> "Removed $removed items.$dirs"
                else -> "Undo finished.$dirs"
            }
        } else {
            if (moved > 0) {
                "Undid $moved files. Some files need attention.$dirs"
            } else {
                "Undid $removed items. Some files need attention.$dirs"
            }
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
                        cleanPlanId = item.optString("clean_plan_id"),
                        operationId = item.optString("operation_id"),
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
        val payload = JSONObject().put("kinds", JSONArray(listOf("exact")))
        val result = SiftBridgeClient.call(handle, "duplicate.plan", payload).getJSONObject("result")
        val id = result.optString("plan_id")
        duplicatePlanId = id
        refreshDuplicateGroups(id)
        return duplicateSummary(id)
    }

    private fun duplicateSummary(planId: String): DuplicatePlanUi = DuplicatePlanUi(
        planId = planId,
        exactGroups = duplicateGroupsCache.size,
        removeCount = duplicateGroupsCache.sumOf { it.removeCount },
    )

    private fun fetchDuplicateGroups(
        planId: String,
        cursor: Int,
        limit: Int,
        groupId: String? = null,
        copiesCursor: Int = 0,
    ): DuplicateGroupsPageUi {
        val payload = JSONObject()
            .put("plan_id", planId)
            .put("cursor", cursor)
            .put("limit", limit)
            .put("copies_cursor", copiesCursor)
            .put("copies_limit", 50)
        if (groupId != null) payload.put("group_id", groupId).put("copies_limit", 1000)
        val result = SiftBridgeClient.call(handle, "duplicate.groups", payload).getJSONObject("result")
        val groups = parseDuplicateGroups(result.optJSONArray("groups") ?: JSONArray())
        return DuplicateGroupsPageUi(
            groups = groups,
            total = result.optInt("total", groups.size),
            nextCursor = if (result.isNull("next_cursor")) null else result.optInt("next_cursor"),
        )
    }

    private fun refreshDuplicateGroups(planId: String) {
        val page = fetchDuplicateGroups(planId, 0, 20)
        duplicateGroupsCache = page.groups
        duplicateGroupsNextCursor = page.nextCursor
        duplicateGroupsTotal = page.total
    }

    override fun hasMoreDuplicateGroups(): Boolean = duplicateGroupsNextCursor != null

    override fun loadMoreDuplicateGroups() {
        val planId = duplicatePlanId ?: return
        val cursor = duplicateGroupsNextCursor ?: return
        val page = fetchDuplicateGroups(planId, cursor, 20)
        val existing = duplicateGroupsCache.map { it.id }.toSet()
        duplicateGroupsCache = duplicateGroupsCache + page.groups.filter { it.id !in existing }
        duplicateGroupsNextCursor = page.nextCursor
        duplicateGroupsTotal = page.total
    }

    private fun parseDuplicateGroups(raw: JSONArray): List<DuplicateGroupUi> {
        val out = mutableListOf<DuplicateGroupUi>()
        for (i in 0 until raw.length()) {
            val group = raw.getJSONObject(i)
            val keeperRaw = group.getJSONObject("keeper")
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
            val groupId = group.optString("group_id")
            duplicateCopiesNextCursor[groupId] =
                if (group.isNull("copies_next_cursor")) null else group.optInt("copies_next_cursor")
            val copyTotal = group.optInt("copy_total", copies.size)
            out.add(
                DuplicateGroupUi(
                    id = groupId,
                    keeper = keeper,
                    copies = copies,
                    copyCount = copyTotal,
                    loadedCount = copies.size,
                    keepCount = copies.count { it.effective == ReviewState.Keep },
                    removeCount = copies.count { it.effective == ReviewState.Remove },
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

    override fun duplicateGroups(): List<DuplicateGroupUi> = duplicateGroupsCache

    override fun loadMoreDuplicateCopies(groupId: String) {
        val planId = duplicatePlanId ?: return
        val cursor = duplicateCopiesNextCursor[groupId] ?: return
        val page = fetchDuplicateGroups(planId, 0, 20, groupId = groupId, copiesCursor = cursor)
        val fetched = page.groups.firstOrNull() ?: return
        val idx = duplicateGroupsCache.indexOfFirst { it.id == groupId }
        if (idx >= 0) {
            val old = duplicateGroupsCache[idx]
            val merged = old.copy(
                copies = old.copies + fetched.copies,
                loadedCount = old.loadedCount + fetched.copies.size,
                copyCount = fetched.copyCount,
            )
            duplicateGroupsCache = duplicateGroupsCache.toMutableList().also { it[idx] = merged }
        }
    }

    private fun mergeDecisionGroups(result: JSONObject) {
        val updated = parseDuplicateGroups(result.optJSONArray("groups") ?: JSONArray()).associateBy { it.id }
        if (updated.isEmpty()) return
        duplicateGroupsCache = duplicateGroupsCache.map { group -> updated[group.id] ?: group }
    }

    private fun setDecision(groupId: String, paths: List<String>, state: ReviewState) {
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
        mergeDecisionGroups(result)
    }

    private fun updateCachedCopies(groupId: String, update: (DuplicateCopyUi) -> DuplicateCopyUi) {
        val idx = duplicateGroupsCache.indexOfFirst { it.id == groupId }
        if (idx < 0) return
        val old = duplicateGroupsCache[idx]
        val copies = old.copies.map(update)
        val merged = old.copy(
            copies = copies,
            keepCount = copies.count { it.effective == ReviewState.Keep },
            removeCount = copies.count { it.effective == ReviewState.Remove },
        )
        duplicateGroupsCache = duplicateGroupsCache.toMutableList().also { it[idx] = merged }
    }

    fun optimisticDecide(groupId: String, copyId: String, state: ReviewState) {
        updateCachedCopies(groupId) { copy ->
            if (copy.path == copyId) copy.copy(state = state, effective = state) else copy
        }
    }

    fun optimisticKeepAll(groupId: String) {
        updateCachedCopies(groupId) { copy ->
            copy.copy(state = ReviewState.Keep, effective = ReviewState.Keep)
        }
    }

    fun optimisticRemoveAll(groupId: String) {
        updateCachedCopies(groupId) { copy ->
            copy.copy(state = ReviewState.Remove, effective = ReviewState.Remove)
        }
    }

    override fun decideDuplicate(groupId: String, copyId: String, state: ReviewState) {
        setDecision(groupId, listOf(copyId), state)
    }

    private fun allCopyPaths(groupId: String): List<String> {
        val planId = duplicatePlanId ?: return emptyList()
        val paths = mutableListOf<String>()
        var cursor = 0
        while (true) {
            val page = fetchDuplicateGroups(planId, 0, 20, groupId = groupId, copiesCursor = cursor)
            val group = page.groups.firstOrNull() ?: break
            paths.addAll(group.copies.map { it.path })
            val next = duplicateCopiesNextCursor[groupId] ?: break
            if (next <= cursor) break
            cursor = next
        }
        return paths
    }

    override fun keepAllDuplicates(groupId: String) {
        val paths = allCopyPaths(groupId)
        if (paths.isNotEmpty()) setDecision(groupId, paths, ReviewState.Keep)
    }

    override fun removeAllExactDuplicates(groupId: String) {
        val paths = allCopyPaths(groupId)
        if (paths.isNotEmpty()) setDecision(groupId, paths, ReviewState.Remove)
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

    override fun emptyDirsPreview(): EmptyDirsUi =
        parseEmptyDirs(SiftBridgeClient.call(handle, "library.empty_dirs.preview").getJSONObject("result"))

    override fun cleanEmptyDirs(): EmptyDirsUi =
        parseEmptyDirs(SiftBridgeClient.call(handle, "library.empty_dirs.clean").getJSONObject("result"))

    private fun parseEmptyDirs(result: JSONObject): EmptyDirsUi {
        val raw = result.optJSONArray("dirs") ?: JSONArray()
        val dirs = buildList {
            for (i in 0 until raw.length()) add(raw.optString(i))
        }
        return EmptyDirsUi(count = result.optInt("count", dirs.size), dirs = dirs)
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
    val duplicatesJson = optJSONObject("duplicates")
    val duplicates = DuplicateSummaryUi(
        active = duplicatesJson?.optBoolean("active", false) == true,
        groups = duplicatesJson?.optInt("groups", 0) ?: 0,
        copies = duplicatesJson?.optInt("copies", 0) ?: 0,
        bytes = duplicatesJson?.optLong("bytes", 0) ?: 0,
    )
    val totalWork = moves + if (duplicates.active) duplicates.copies else 0
    return PlanSummaryUi(
        id = optString("plan_id"),
        title = "Preview",
        subtitle = when {
            totalWork == 0 -> "Nothing to move."
            duplicates.active -> "$moves folder moves and ${duplicates.copies} copies to Trash."
            else -> "$moves files will move into $groups ${if (groups == 1) "folder" else "folders"}."
        },
        moveCount = totalWork,
        itemNoun = "files",
        applyActionLabel = if (totalWork > 0) "Apply $totalWork moves" else null,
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
        duplicates = duplicates,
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
                sourcePath = source,
                kind = item.optString("kind", "image").ifBlank { "image" },
                extension = source.substringAfterLast('.', "").lowercase(),
                sizeBytes = item.optLong("size", 0),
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
    val moved = counts.optLong("moved", 0) + counts.optLong("copied", 0) +
        counts.optLong("linked", 0) + counts.optLong("removed", 0)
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
        kind == "restore" -> "Restore from Trash"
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
        is PlanEdit.RemoveExactDuplicates -> JSONObject().put("remove_exact_duplicates", remove)
    }
}

private fun formatBytes(bytes: Long): String {
    val mb = bytes / 1_000_000.0
    return if (mb >= 1.0) String.format(Locale.US, "%.1f MB", mb) else "$bytes bytes"
}
