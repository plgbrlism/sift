package app.sift.android

import android.os.SystemClock
import android.view.WindowManager
import androidx.test.core.app.ActivityScenario
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.sift.android.data.SiftBridgeClient
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.security.MessageDigest
import java.util.Locale

@RunWith(AndroidJUnit4::class)
class RealDataDeviceTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext
    private val root = File("/sdcard/Pictures/Cleanup")
    private val takeout = File(root, "Takeout")
    private val cacheDir = File(context.cacheDir, "sift")

    private fun launchForeground(): ActivityScenario<MainActivity> {
        val scenario = ActivityScenario.launch(MainActivity::class.java)
        scenario.onActivity { activity ->
            activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }
        return scenario
    }

    private fun requireReal() {
        val args = InstrumentationRegistry.getArguments()
        assumeTrue("real data test needs -e realdata 1", args.getString("realdata") == "1")
        assumeTrue("real data folder missing", takeout.isDirectory)
    }

    private fun ms(nanos: Long): Long = nanos / 1_000_000

    private fun openLibrary(): Pair<Long, Long> {
        val payload = JSONObject()
            .put("root", root.absolutePath)
            .put("cache_dir", cacheDir.absolutePath)
            .put("name", "Cleanup")
            .put("time_zone", "Asia/Manila")
        val start = SystemClock.elapsedRealtimeNanos()
        val response = SiftBridgeClient.open("library.open", payload).getJSONObject("result")
        return response.getLong("handle") to ms(SystemClock.elapsedRealtimeNanos() - start)
    }

    private fun runJob(
        handle: Long,
        op: String,
        payload: JSONObject,
        ro: JSONObject? = null,
        key: String = op,
    ): Pair<JSONObject, Long> {
        val events = JSONArray()
        val start = SystemClock.elapsedRealtimeNanos()
        val jobId = SiftBridgeClient.startJob(handle, op, payload)
        val outcome = SiftBridgeClient.waitJob(handle, jobId) { progress ->
            events.put(
                JSONObject()
                    .put("t_ms", ms(SystemClock.elapsedRealtimeNanos() - start))
                    .put("phase", progress.phase)
                    .put("done", progress.done)
                    .put("total", progress.total)
                    .put("unit", progress.unit)
                    .put("message", progress.message),
            )
        }
        val elapsed = ms(SystemClock.elapsedRealtimeNanos() - start)
        val result = outcome.result ?: JSONObject()
        if (outcome.state != "succeeded") {
            result.put("_state", outcome.state)
            result.put("_error", outcome.error?.message ?: "")
        }
        ro?.put(key, JSONObject().put("ms", elapsed).put("state", outcome.state).put("result", result).put("events", events))
        return result to elapsed
    }

    private fun call(
        handle: Long,
        op: String,
        payload: JSONObject = JSONObject(),
        ro: JSONObject? = null,
        key: String = op,
    ): Pair<JSONObject, Long> {
        val start = SystemClock.elapsedRealtimeNanos()
        val result = SiftBridgeClient.call(handle, op, payload).getJSONObject("result")
        val elapsed = ms(SystemClock.elapsedRealtimeNanos() - start)
        ro?.put(key, JSONObject().put("ms", elapsed).put("result", result))
        return result to elapsed
    }

    private fun countFiles(dir: File): Int {
        var count = 0
        dir.walkTopDown().forEach { if (it.isFile) count++ }
        return count
    }

    private fun countDataFiles(dir: File): Int {
        var count = 0
        dir.walkTopDown().onEnter { it.name != ".sift" }.forEach { if (it.isFile) count++ }
        return count
    }

    private fun sha256(file: File): String {
        val md = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { input ->
            val buffer = ByteArray(1 shl 20)
            while (true) {
                val n = input.read(buffer)
                if (n <= 0) break
                md.update(buffer, 0, n)
            }
        }
        return md.digest().joinToString("") { "%02x".format(it) }
    }

    private fun saveReport(name: String, report: JSONObject) {
        val out = File(context.getExternalFilesDir(null), "realdata-$name.json")
        out.parentFile?.mkdirs()
        out.writeText(report.toString(2))
        Log.i("SiftRealData", "REPORT $name -> ${out.absolutePath}")
        Log.i("SiftRealData", report.toString())
    }

    private fun planPayload(rule: String, allFiles: Boolean): JSONObject {
        val payload = JSONObject()
            .put("mode", if (allFiles) "any_files.date_calendar" else "date.calendar")
            .put("granularity", rule)
            .put("layout", "flat")
            .put("include_exact_duplicates", false)
        if (allFiles) payload.put("date_source", "modified")
        return payload
    }

    private fun fetchDuplicateGroups(handle: Long, planId: String): JSONArray {
        val all = JSONArray()
        var cursor: Int? = 0
        while (cursor != null) {
            val response = SiftBridgeClient.call(
                handle,
                "duplicate.groups",
                JSONObject().put("plan_id", planId).put("cursor", cursor).put("limit", 500).put("copies_limit", 1),
            ).getJSONObject("result")
            val page = response.getJSONArray("groups")
            for (i in 0 until page.length()) all.put(page.getJSONObject(i))
            cursor = if (response.isNull("next_cursor")) null else response.optInt("next_cursor")
        }
        return all
    }

    @Test
    fun coldScanAndPreviewBenchmarks() {
        requireReal()
        val scenario = launchForeground()
        try {
        val report = JSONObject()
            .put("started_at", System.currentTimeMillis())
            .put("root", root.absolutePath)
            .put("cache_dir", cacheDir.absolutePath)
            .put("cache_entries_before", cacheDir.list()?.size ?: 0)
            .put("takeout_files", countFiles(takeout))
            .put("total_files", countFiles(root))

        val (handle, openMs) = openLibrary()
        report.put("open_cold_ms", openMs)
        val reconcile = call(handle, "library.reconcile", JSONObject(), report, "reconcile_cold")
        report.put("reconcile_cold", reconcile.first)

        val (scan, scanMs) = runJob(handle, "library.scan", JSONObject(), report, "scan_cold")
        report.put("scan_cold_files", scan.optInt("files", -1))
        report.put("scan_cold_added", scan.optInt("added", -1))
        report.put("scan_cold_changed", scan.optInt("changed", -1))
        report.put("scan_cold_removed", scan.optInt("removed", -1))

        SiftBridgeClient.close(handle)

        // Warm reopen should not need another scan to show the library.
        val (handle2, warmOpenMs) = openLibrary()
        report.put("open_warm_ms", warmOpenMs)
        call(handle2, "library.reconcile", JSONObject(), report, "reconcile_warm")
        val (rescan, _) = runJob(handle2, "library.scan", JSONObject(), report, "scan_warm")
        report.put("scan_warm_files", rescan.optInt("files", -1))

        for (rule in listOf("week", "month", "year")) {
            val payload = planPayload(rule, false)
            val (plan, _) = runJob(handle2, "plan.create", payload, report, "plan_media_$rule")
            report.put("plan_media_${rule}_id", plan.optString("plan_id"))
            report.put("plan_media_${rule}_items", plan.optInt("items", -1))
            report.put("plan_media_${rule}_moves", plan.optInt("moves", -1))
            report.put("plan_media_${rule}_groups", plan.optInt("groups", -1))
            report.put("plan_media_${rule}_blocked", plan.optInt("blocked", -1))
            report.put("plan_media_${rule}_excluded", plan.optInt("excluded", -1))
        }
        val (allPlan, _) = runJob(handle2, "plan.create", planPayload("week", true), report, "plan_all_files")
        report.put("plan_all_files_items", allPlan.optInt("items", -1))
        report.put("plan_all_files_moves", allPlan.optInt("moves", -1))
        report.put("plan_all_files_blocked", allPlan.optInt("blocked", -1))

        saveReport("cold-preview-checkpoint", report)
        val (dupSummary, _) = call(
            handle2,
            "duplicate.plan",
            JSONObject().put("kinds", JSONArray(listOf("exact"))),
            report,
            "duplicate_plan",
        )
        val dupId = dupSummary.optString("plan_id")
        report.put("duplicate_plan_id", dupId)
        saveReport("cold-preview-dup-created", report)
        val groupsStart = SystemClock.elapsedRealtimeNanos()
        val groups = fetchDuplicateGroups(handle2, dupId)
        report.put("duplicate_groups_fetch_ms", ms(SystemClock.elapsedRealtimeNanos() - groupsStart))
        var copies = 0
        for (i in 0 until groups.length()) copies += groups.getJSONObject(i).optInt("copy_total", 0)
        report.put("duplicate_groups", groups.length())
        report.put("duplicate_copies", copies)

        val (emptyDirs, _) = call(handle2, "library.empty_dirs.preview", JSONObject(), report, "empty_dirs_preview")
        report.put("empty_dirs_count", emptyDirs.optInt("count", -1))
        val (trash, _) = call(handle2, "trash.list", JSONObject(), report, "trash_list")
        report.put("trash_initial_items", trash.optJSONArray("items")?.length() ?: 0)

        report.put("scan_expected_files", 23685)
        report.put("expected_media_files", 11836)
        report.put("scan_matches", scan.optInt("files", -1) == 23685)
        report.put("media_items_match", allPlan.optInt("items", -1) == 23685)
        saveReport("cold-preview", report)
        SiftBridgeClient.close(handle2)

        assertEquals("scan file count", 23685, scan.optInt("files", -1))
        assertEquals("all files plan items", 23685, allPlan.optInt("items", -1))
        } finally { scenario.close() }
    }

    @Test
    fun duplicateCleanupAndRestore() {
        requireReal()
        val scenario = launchForeground()
        val probeDir = File(takeout, "zz_sift_dup_probe")
        try {
            val report = JSONObject()
            probeDir.mkdirs()
            val mediaExts = setOf("jpg", "jpeg", "png", "webp", "gif", "heic", "mp4", "mov", "mkv", "webm", "m4v")
            val sources = takeout.walkTopDown()
                .filter { it.isFile && it.length() < 2_000_000 && !it.path.contains("zz_sift_dup_probe") && it.extension.lowercase() in mediaExts }
                .take(2)
                .toList()
            assertTrue("need two real media files for duplicate probe", sources.size == 2)
            val probeFiles = sources.map { src ->
                val copy = File(probeDir, "dup_${src.name}")
                src.copyTo(copy, overwrite = true)
                report.put("probe_source_${probeFilesCount(report)}", src.absolutePath)
                copy
            }
            report.put("probe_files", probeFiles.map { it.absolutePath })
            val (handle, _) = openLibrary()
            val (dupSummary, _) = call(
                handle,
                "duplicate.plan",
                JSONObject().put("kinds", JSONArray(listOf("exact"))),
                report,
                "duplicate_plan",
            )
            val dupId = dupSummary.getString("plan_id")
            val groups = fetchDuplicateGroups(handle, dupId)
            report.put("groups", groups.length())
            assertTrue("need at least one exact group for cleanup test", groups.length() >= 1)
            val group = groups.getJSONObject(0)
            val keeperPath = group.getJSONObject("keeper").getString("path")
            val copies = group.optJSONArray("copies") ?: JSONArray()
            assertTrue("group copy missing", copies.length() > 0)
            val copyPath = copies.getJSONObject(0).getString("path")
            val keeperFile = File(root, keeperPath)
            val copyFile = File(root, copyPath)
            val keeperHash = sha256(keeperFile)
            val copyHash = sha256(copyFile)
            report.put("keeper_path", keeperPath).put("copy_path", copyPath)
            report.put("keeper_hash", keeperHash).put("copy_hash", copyHash)

            val (cleanPlan, _) = call(handle, "duplicate.clean.create", JSONObject().put("plan_id", dupId), report, "clean_create")
            val cleanId = cleanPlan.getString("plan_id")
            report.put("clean_id", cleanId)
            val (cleanApply, _) = runJob(handle, "plan.apply", JSONObject().put("plan_id", cleanId), report, "clean_apply")
            val opId = cleanApply.optString("operation_id")
            report.put("clean_apply_result", cleanApply)
            assertTrue("copy should leave original place", !copyFile.exists())
            assertTrue("keeper should stay", keeperFile.exists() && sha256(keeperFile) == keeperHash)

            val (trash, _) = call(handle, "trash.list", JSONObject(), report, "trash_after_clean")
            report.put("trash_items_after_clean", trash.optJSONArray("items")?.length() ?: 0)
            assertTrue("copy should be in trash", (trash.optJSONArray("items")?.length() ?: 0) > 0)

            val (undoPlan, _) = call(handle, "undo.prepare", JSONObject().put("operation_id", opId), report, "undo_prepare")
            val undoId = undoPlan.getJSONObject("plan").getString("plan_id")
            report.put("undo_id", undoId)
            val (undoResult, _) = runJob(
                handle,
                "undo.apply",
                JSONObject().put("plan_id", undoId).put("operation_id", opId),
                report,
                "undo_apply",
            )
            report.put("undo_result", undoResult)
            assertTrue("undo should restore copy", copyFile.exists())
            assertEquals("restored copy hash", copyHash, sha256(copyFile))
            assertEquals("keeper hash after undo", keeperHash, sha256(keeperFile))
            saveReport("duplicate-cleanup", report)
            SiftBridgeClient.close(handle)
        } finally {
            probeDir.deleteRecursively()
            scenario.close()
        }
    }

    private fun probeFilesCount(report: JSONObject): Int {
        var n = 0
        while (report.has("probe_source_$n")) n++
        return n
    }

    @Test
    fun applyUndoSelected() {
        requireReal()
        val scenario = launchForeground()
        try {
        val args = InstrumentationRegistry.getArguments()
        val kind = args.getString("sortKind") ?: "date"
        val rule = args.getString("rule") ?: "week"
        val label = "${kind}_${rule}"
        val report = JSONObject().put("sort_kind", kind).put("rule", rule)
        val allFiles = kind == "all"
        val expected = if (allFiles) 23685 else 11836
        val takeoutBefore = countFiles(takeout)
        val totalBefore = countDataFiles(root)
        report.put("takeout_before", takeoutBefore).put("total_before", totalBefore)

        val (handle, _) = openLibrary()
        val (plan, _) = runJob(handle, "plan.create", planPayload(rule, allFiles), report, "plan_create")
        val planId = plan.getString("plan_id")
        report.put("plan_id", planId)
        report.put("plan_items", plan.optInt("items", -1))
        report.put("plan_moves", plan.optInt("moves", -1))
        assertEquals("plan item count", expected, plan.optInt("items", -1))

        val (applyResult, _) = runJob(handle, "plan.apply", JSONObject().put("plan_id", planId), report, "apply")
        val operationId = applyResult.optString("operation_id")
        report.put("apply_result", applyResult)
        report.put("takeout_after_apply", countFiles(takeout))
        report.put("total_after_apply", countDataFiles(root))
        report.put("operation_id", operationId)
        assertEquals("apply state", "applied", applyResult.optString("state"))
        assertEquals("apply failed count", 0, applyResult.optInt("failed", -1))
        if (allFiles) {
            assertEquals("all files moved out of Takeout", 0, countFiles(takeout))
        } else {
            assertEquals("only media moved out of Takeout", takeoutBefore - expected, countFiles(takeout))
        }

        val (undoPlan, _) = call(handle, "undo.prepare", JSONObject().put("operation_id", operationId), report, "undo_prepare")
        val undoId = undoPlan.getJSONObject("plan").getString("plan_id")
        val (undoResult, _) = runJob(
            handle,
            "undo.apply",
            JSONObject().put("plan_id", undoId).put("operation_id", operationId),
            report,
            "undo_apply",
        )
        report.put("undo_result", undoResult)
        report.put("takeout_after_undo", countFiles(takeout))
        report.put("total_after_undo", countDataFiles(root))
        saveReport("apply-undo-$label", report)
        assertTrue("undo should restore all", undoResult.optBoolean("all_restored", false))
        assertEquals("takeout restored count", takeoutBefore, countFiles(takeout))
        assertEquals("total restored count", totalBefore, countDataFiles(root))
        SiftBridgeClient.close(handle)
        } finally { scenario.close() }
    }

    @Test
    fun startApplyWeekForCrash() {
        requireReal()
        assumeTrue("needs -e realdata 1", InstrumentationRegistry.getArguments().getString("realdata") == "1")
        val scenario = launchForeground()
        try {
            val (handle, _) = openLibrary()
            val (plan, _) = runJob(handle, "plan.create", planPayload("week", false), null, "plan")
            val planId = plan.getString("plan_id")
            val marker = File(context.getExternalFilesDir(null), "crash-marker.json")
            marker.writeText(JSONObject().put("plan_id", planId).put("started_ms", System.currentTimeMillis()).toString())
            val jobId = SiftBridgeClient.startJob(handle, "plan.apply", JSONObject().put("plan_id", planId))
            marker.writeText(JSONObject().put("plan_id", planId).put("job_id", jobId).put("started_ms", System.currentTimeMillis()).toString())
            // Stay alive until host force-stops the app.
            val deadline = System.currentTimeMillis() + 180_000
            while (System.currentTimeMillis() < deadline) {
                Thread.sleep(500)
            }
            error("host did not force-stop app during apply")
        } finally {
            scenario.close()
        }
    }

    @Test
    fun recoverAfterCrash() {
        requireReal()
        val marker = File(context.getExternalFilesDir(null), "crash-marker.json")
        val markerText = if (marker.isFile) marker.readText() else "{}"
        val markerJson = runCatching { JSONObject(markerText) }.getOrDefault(JSONObject())
        val report = JSONObject().put("marker", markerText)
        val scenario = launchForeground()
        try {
            Log.i("SiftRealData", "recovery: opening")
            val (handle, openMs) = openLibrary()
            Log.i("SiftRealData", "recovery: reconcile")
            report.put("open_after_crash_ms", openMs)
            call(handle, "library.reconcile", JSONObject(), report, "reconcile_after_crash")
            Log.i("SiftRealData", "recovery: history")
            val (history, _) = call(handle, "history.list", JSONObject().put("cursor", 0).put("limit", 50), report, "history_after_crash")
            Log.i("SiftRealData", "recovery: undo prepare")
            report.put("history", history)
            val ops = history.getJSONArray("operations")
            assertTrue("need history after crash", ops.length() > 0)
            val markerPlanId = markerJson.optString("plan_id")
            val operations = (0 until ops.length()).map { ops.getJSONObject(it) }
            val op = operations.firstOrNull {
                markerPlanId.isNotEmpty() && it.optString("plan_id") == markerPlanId
            } ?: operations.firstOrNull {
                it.optString("state") !in setOf("applied", "undone")
            } ?: ops.getJSONObject(0)
            val opId = op.getString("op_id")
            report.put("recovered_op_id", opId).put("recovered_op_state", op.optString("state"))
            val (undoPlan, _) = call(handle, "undo.prepare", JSONObject().put("operation_id", opId), report, "undo_prepare")
            val undoId = undoPlan.getJSONObject("plan").getString("plan_id")
            Log.i("SiftRealData", "recovery: undo apply $undoId")
            val (undoResult, _) = runJob(
                handle,
                "undo.apply",
                JSONObject().put("plan_id", undoId).put("operation_id", opId),
                report,
                "undo_apply",
            )
            report.put("undo_result", undoResult)
            report.put("takeout_after_recovery", countFiles(takeout))
            assertEquals("all recovered to Takeout", 23684, countFiles(takeout))
            saveReport("crash-recovery", report)
            SiftBridgeClient.close(handle)
        } finally {
            scenario.close()
        }
    }

    @Test
    fun emptyFoldersFullAfterAllFiles() {
        requireReal()
        val scenario = launchForeground()
        val report = JSONObject()
        val hiddenProbe = File(takeout, "zz_hidden_probe")
        val emptyProbe = File(takeout, "zz_empty_probe")
        try {
            hiddenProbe.mkdirs()
            emptyProbe.mkdirs()
            File(hiddenProbe, ".keep").writeText("keep")
            val (handle, _) = openLibrary()
            val (preview, _) = call(handle, "library.empty_dirs.preview", JSONObject(), report, "empty_preview")
            report.put("empty_preview", preview)
            val dirs = preview.getJSONArray("dirs").toString()
            assertTrue("empty probe should be listed", dirs.contains("zz_empty_probe"))
            assertTrue("hidden probe should not be listed", !dirs.contains("zz_hidden_probe"))
            val (clean, _) = call(handle, "library.empty_dirs.clean", JSONObject(), report, "empty_clean")
            report.put("empty_clean", clean)
            assertTrue("empty probe removed", !emptyProbe.exists())
            assertTrue("hidden probe kept", hiddenProbe.isDirectory && File(hiddenProbe, ".keep").isFile)
            saveReport("empty-folders", report)
            SiftBridgeClient.close(handle)
        } finally {
            hiddenProbe.deleteRecursively()
            emptyProbe.deleteRecursively()
            scenario.close()
        }
    }
}
