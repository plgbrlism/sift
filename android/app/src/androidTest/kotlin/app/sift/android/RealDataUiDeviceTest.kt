package app.sift.android

import android.accessibilityservice.AccessibilityService
import android.graphics.Bitmap
import android.os.Debug
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.util.Log
import android.view.WindowManager
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONObject
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.io.FileOutputStream

@RunWith(AndroidJUnit4::class)
class RealDataUiDeviceTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext
    private val root = File("/sdcard/Pictures/Cleanup")

    private fun saveBitmap(name: String, bitmap: Bitmap) {
        val dir = File(context.getExternalFilesDir(null), "ui-real")
        dir.mkdirs()
        FileOutputStream(File(dir, "$name.png")).use {
            bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)
        }
    }

    private fun shot(name: String) {
        val bitmap = instrumentation.uiAutomation.takeScreenshot() ?: return
        try {
            saveBitmap(name, bitmap)
        } finally {
            bitmap.recycle()
        }
    }

    private fun swipeShowAll() {
        compose.onNodeWithTag("show-all-list").performTouchInput {
            swipeUp(startY = bottom * 0.85f, endY = top + 20f, durationMillis = 180)
        }
    }

    private fun shell(command: String): String {
        val fd = instrumentation.uiAutomation.executeShellCommand(command)
        return ParcelFileDescriptor.AutoCloseInputStream(fd).use { input ->
            input.readBytes().toString(Charsets.UTF_8)
        }
    }

    private fun requireReal() {
        val args = InstrumentationRegistry.getArguments()
        assumeTrue("real data test needs -e realdata 1", args.getString("realdata") == "1")
        assumeTrue("real data folder missing", File(root, "Takeout").isDirectory)
    }

    private fun waitText(text: String, timeout: Long = 120_000) {
        compose.waitUntil(timeout) {
            compose.onAllNodes(hasText(text, substring = true))
                .fetchSemanticsNodes().isNotEmpty()
        }
    }

    private fun back() {
        instrumentation.uiAutomation.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK)
    }

    @Test
    fun realDataWarmUiAndScreens() {
        requireReal()
        val prefs = context.getSharedPreferences("sift", 0)
        prefs.edit().clear()
            .putString("root", root.absolutePath)
            .putLong("scan_count_${root.absolutePath}", 23685)
            .putString("scan_label_${root.absolutePath}", "Scanned earlier")
            .putString("date_rule", "week")
            .putBoolean("include_all_files", false)
            .commit()
        val report = JSONObject()
        val scenario = ActivityScenario.launch(MainActivity::class.java)
        scenario.onActivity { activity ->
            activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }
        try {
            val t0 = SystemClock.elapsedRealtimeNanos()
            waitText("Sort by date", 30_000)
            report.put("warm_ui_visible_ms", (SystemClock.elapsedRealtimeNanos() - t0) / 1_000_000)
            shot("01-library-home")
            // Cached summary appears immediately; wait for the background reconcile to finish.
            waitText("Refresh files", 30_000)

            val t1 = SystemClock.elapsedRealtimeNanos()
            compose.onNodeWithTag("sort-button").performClick()
            waitText("Apply", 120_000)
            report.put("plan_preview_ui_ms", (SystemClock.elapsedRealtimeNanos() - t1) / 1_000_000)
            shot("02-plan-preview")

            back()
            waitText("Sort by date", 30_000)

            val t2 = SystemClock.elapsedRealtimeNanos()
            compose.onNodeWithContentDescription("Misc").performClick()
            waitText("Duplicates", 20_000)
            compose.onNodeWithText("Duplicates").performClick()
            waitText("Find duplicates", 20_000)
            compose.onNodeWithText("Find duplicates").also {
                runCatching { it.performScrollTo() }
            }.performClick()
            waitText("No exact copies found", 60_000)
            report.put("duplicate_check_ui_ms", (SystemClock.elapsedRealtimeNanos() - t2) / 1_000_000)
            shot("04-duplicates")

            val mem = Debug.MemoryInfo()
            Debug.getMemoryInfo(mem)
            report.put("pss_kb", mem.totalPss)
            report.put("java_heap_kb", Debug.getRuntimeStat("art.gc.java-heap-live-size")?.toLongOrNull() ?: -1)
            report.put("native_heap_kb", Debug.getRuntimeStat("art.gc.java-heap-limit")?.toLongOrNull() ?: -1)
            val out = File(context.getExternalFilesDir(null), "realdata-ui.json")
            out.writeText(report.toString(2))
            Log.i("SiftRealData", "UI REPORT ${report}")
            assertTrue("warm UI should be visible", report.getLong("warm_ui_visible_ms") < 5_000)
        } finally {
            scenario.close()
        }
    }
    @Test
    fun realDataGridStressFling() {
        requireReal()
        val prefs = context.getSharedPreferences("sift", 0)
        prefs.edit().clear()
            .putString("root", root.absolutePath)
            .putLong("scan_count_${root.absolutePath}", 23685)
            .putString("scan_label_${root.absolutePath}", "Scanned earlier")
            .putString("date_rule", "week")
            .putBoolean("include_all_files", false)
            .commit()
        val report = JSONObject()
        val scenario = ActivityScenario.launch(MainActivity::class.java)
        scenario.onActivity { activity ->
            activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }
        try {
            waitText("Sort by date", 30_000)
            waitText("Refresh files", 30_000)
            compose.onNodeWithTag("sort-button").performClick()
            waitText("Apply", 120_000)
            compose.onNodeWithText("Show all").performClick()
            waitText("All moves", 30_000)
            Thread.sleep(2000)

            // Memory pass without screenshots so bitmaps do not distort PSS.
            val startMem = Debug.MemoryInfo()
            Debug.getMemoryInfo(startMem)
            report.put("memory_pass_start_pss_kb", startMem.totalPss)
            val memoryStart = SystemClock.elapsedRealtime()
            var memorySwipes = 0
            while (SystemClock.elapsedRealtime() - memoryStart < 4_000) {
                swipeShowAll()
                memorySwipes++
            }
            Thread.sleep(500)
            val warmedMem = Debug.MemoryInfo()
            Debug.getMemoryInfo(warmedMem)
            report.put("memory_pass_end_pss_kb", warmedMem.totalPss)
            report.put("memory_pass_swipes", memorySwipes)

            // Frame pass: no screenshots, no PSS polling.
            shell("dumpsys gfxinfo ${context.packageName} reset")
            val start = SystemClock.elapsedRealtime()
            var swipes = 0
            while (SystemClock.elapsedRealtime() - start < 30_000) {
                swipeShowAll()
                swipes++
            }
            val endMem = Debug.MemoryInfo()
            Debug.getMemoryInfo(endMem)
            report.put("start_pss_kb", warmedMem.totalPss)
            report.put("end_pss_kb", endMem.totalPss)
            report.put("max_pss_kb", maxOf(startMem.totalPss, warmedMem.totalPss, endMem.totalPss))
            report.put("swipes", swipes)
            report.put("elapsed_ms", SystemClock.elapsedRealtime() - start)

            val gfx = shell("dumpsys gfxinfo ${context.packageName}")
            val outDir = File(context.getExternalFilesDir(null), "ui-real")
            outDir.mkdirs()
            File(outDir, "stress-gfxinfo.txt").writeText(gfx)
            val total = Regex("Total frames rendered: (\\d+)").find(gfx)?.groupValues?.get(1)?.toIntOrNull() ?: -1
            val janky = Regex("Janky frames: (\\d+)").find(gfx)?.groupValues?.get(1)?.toIntOrNull() ?: -1
            val p50 = Regex("50th percentile: (\\d+)ms").find(gfx)?.groupValues?.get(1)?.toIntOrNull() ?: -1
            val p90 = Regex("90th percentile: (\\d+)ms").find(gfx)?.groupValues?.get(1)?.toIntOrNull() ?: -1
            val p95 = Regex("95th percentile: (\\d+)ms").find(gfx)?.groupValues?.get(1)?.toIntOrNull() ?: -1
            val p99 = Regex("99th percentile: (\\d+)ms").find(gfx)?.groupValues?.get(1)?.toIntOrNull() ?: -1
            report.put("total_frames", total)
            report.put("janky_frames", janky)
            report.put("p50_ms", p50)
            report.put("p90_ms", p90)
            report.put("p95_ms", p95)
            report.put("p99_ms", p99)

            // Separate visual pass: recycle each screenshot before the next swipe.
            val shots = mutableListOf<String>()
            val shotStart = SystemClock.elapsedRealtime()
            var shotSwipes = 0
            while (SystemClock.elapsedRealtime() - shotStart < 4_000) {
                swipeShowAll()
                shotSwipes++
                if (shotSwipes % 2 != 0) continue
                Thread.sleep(700)
                val snap = instrumentation.uiAutomation.takeScreenshot() ?: continue
                try {
                    val name = "stress-${shots.size + 1}"
                    val colors = mutableSetOf<Int>()
                    for (y in 0 until snap.height step 40) {
                        for (x in 0 until snap.width step 40) colors.add(snap.getPixel(x, y))
                    }
                    report.put("${name}_colors", colors.size)
                    if (shots.isEmpty()) saveBitmap(name, snap)
                    shots.add(name)
                } finally {
                    snap.recycle()
                }
            }
            report.put("screenshot_checks", shots.size)
            report.put("screenshots", shots.toString())
            Thread.sleep(1_000)
            compose.onNodeWithTag("show-all-list").performScrollToIndex(0)
            compose.onNodeWithText("Close").performClick()
            Thread.sleep(500)

            val out = File(context.getExternalFilesDir(null), "realdata-stress.json")
            out.writeText(report.toString(2))
            Log.i("SiftRealData", "STRESS $report")
            assertTrue("swipes ran", swipes > 5)
            assertTrue("frames measured", total > 0)
            assertTrue("screenshot checks ran", shots.isNotEmpty())
            for (name in shots) {
                assertTrue("blank screenshot $name", (report.optInt("${name}_colors") > 20))
            }
        } finally {
            scenario.close()
        }
    }

}
